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
//! | 0 | `totp`, `credential`, `password`, `persistence` | Shared session/challenge credentials and OS randomness; password policy; migrator and pools |
//! | 1 | `backup`, `factor_keys`, `session_policy`, `email_code`, `automation`, `contract` | Pure session issuance policy; email-code policy & registration token; automation token policy; wire types |
//! | 2 | `identifier`, `proto`, `mail`, `external` | Password sign-in identifier; Protobuf codecs; mail transports; external identity policy |
//! | 3 | `google`, `outcome`, `delivery` | Google OIDC client; use-case outcomes; outbox and worker |
//! | 4 | `config`, `accounts` | Configuration; transactions over the Identity database |
//! | 5 | `authority` | Use cases: method gate and orchestration; the store stays inside |
//! | 6 | `http` | Contract transport: parse, call one use case, map the outcome |
//! | 7 | `server`, `runtime`, `main` | Socket, process lifecycle and composition |
//!
//! The binary and PostgreSQL integration tests are separate crates. Keep internal policies
//! private and expose only the items their callers need.

pub mod accounts;
pub mod authority;
pub mod automation;
mod backup;
pub mod config;
pub mod contract;
pub mod credential;
pub mod delivery;
pub mod email_code;
pub mod external;
pub mod factor_keys;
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
/// Pure session issuance decisions shared by the account flows.
mod session_policy;
mod totp;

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
        ("totp", 0),
        ("backup", 1),
        ("factor_keys", 1),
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
        ("totp", &[]),
        ("backup", &["password", "credential"]),
        ("factor_keys", &["credential"]),
        ("email_code", &["credential"]),
        ("automation", &["credential"]),
        ("contract", &["credential", "password"]),
        ("identifier", &["email_code", "password"]),
        ("proto", &["contract"]),
        ("mail", &["email_code", "credential"]),
        ("external", &["credential", "email_code"]),
        ("google", &["email_code", "external"]),
        (
            "outcome",
            &["contract", "credential", "email_code", "external"],
        ),
        (
            "delivery",
            &["credential", "email_code", "mail", "factor_keys"],
        ),
        ("config", &["google", "mail", "factor_keys"]),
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
                "backup",
                "totp",
                "factor_keys",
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

    /// Scan whole files so a line break, quoted identifier or constant outside a
    /// function cannot hide another writer. This checks source conventions, not SQL semantics.
    fn session_inserts(source: &str) -> usize {
        let normalized = source
            .replace("\\n", " ")
            .replace("\\t", " ")
            .to_ascii_lowercase();
        let words: Vec<_> = normalized
            .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .filter(|word| !word.is_empty())
            .collect();
        words
            .windows(3)
            .enumerate()
            .filter(|(i, w)| {
                w[..2] == ["insert", "into"]
                    && (w[2] == "sessions"
                        || (w[2] == "public" && words.get(i + 3) == Some(&"sessions")))
            })
            .count()
    }

    /// An assembled query or SQL file would be invisible to the literal scan.
    /// Inventory the three existing indirect calls, all fed by local literals.
    fn indirect_queries(source: &str) -> Vec<&str> {
        source
            .split("sqlx::")
            .skip(1)
            .filter(|call| {
                call.starts_with("query")
                    || call.starts_with("raw_sql")
                    || call.starts_with("QueryBuilder")
            })
            .filter_map(|call| {
                let (name, rest) = call.split_once(['(', ':']).expect("query arguments");
                let args = if rest.starts_with(":<") {
                    rest.split_once(">(").expect("generic query arguments").1
                } else {
                    rest
                };
                if name.contains("file")
                    || name.starts_with("QueryBuilder")
                    || !args.starts_with('"')
                {
                    Some(call.split_once(')').expect("end of query").0)
                } else {
                    None
                }
            })
            .collect()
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
    fn credential_automation_and_contract_boundaries_hold() {
        let credential = ALLOWED
            .iter()
            .find(|(module, _)| *module == "credential")
            .map(|(_, deps)| *deps)
            .expect("credential row");
        assert!(credential.is_empty());
        for module in ["automation", "contract"] {
            let (_, deps) = ALLOWED.iter().find(|(name, _)| *name == module).unwrap();
            assert!(
                !deps.contains(&"email_code"),
                "{module} depends on email_code"
            );
        }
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
        let mut indirect = Vec::new();
        for (rel, _, mut source) in all_source_files() {
            // Do not let a test module hide production code later in the same file.
            // Only this guard's own examples contain synthetic session inserts.
            if rel == "lib.rs" {
                let start = source.find("\nmod levels {").unwrap();
                let end = start + source[start..].find("\n}").unwrap() + 2;
                source.replace_range(start..end, "");
            }
            let code = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            let compact: String = code.split_whitespace().collect();
            assert!(
                !compact.contains("query_file") && !compact.contains("query_as_file"),
                "review file-based SQL in {rel}"
            );
            for query in indirect_queries(&compact) {
                indirect.push(format!("{rel}: {query})"));
            }
            let count = session_inserts(&code);
            if count != 0 {
                hits.push((rel, count));
            }
        }
        assert_eq!(
            indirect,
            [
                "accounts.rs: query_as(query)",
                "accounts.rs: query(insert)",
                "accounts/deletion.rs: query(statement)",
            ],
            "review new indirect SQL for session writes"
        );
        assert_eq!(hits, [("accounts.rs".to_string(), 2)]);
        let (_, writer) = include_str!("accounts.rs")
            .split_once("\n    async fn issue_session(")
            .expect("issue_session must stay private");
        let (writer, _) = writer.split_once("\n    }").expect("end of issue_session");
        let (params, body) = writer.split_once('{').expect("body of issue_session");
        let params: String = params.split_whitespace().collect();
        assert!(params.contains("grant:SessionGrant,") && !params.contains("SessionPurpose"));
        assert_eq!(
            session_inserts(body),
            2,
            "Product default and explicit two-factor grants only"
        );
    }

    #[test]
    fn session_writer_guard_sees_indirect_and_multiline_sql() {
        for source in [
            "INSERT INTO sessions (id, account_id)",
            "insert   into\tsessions(id)",
            "INSERT INTO public.sessions (id)",
            "INSERT \n INTO\n \"public\".\"sessions\"",
            r#"const SQL: &str = "INSERT\nINTO sessions (id)";"#,
            r#"format!("INSERT INTO sessions VALUES ({id})")"#,
            r#"concat!("INSERT ", "INTO sessions")"#,
        ] {
            assert_eq!(session_inserts(source), 1, "missed: {source}");
        }
        assert_eq!(session_inserts("INSERT INTO registration_sessions (id)"), 0);
        assert_eq!(session_inserts("UPDATE sessions SET revoked_at = now()"), 0);
        for source in [
            r#"sqlx::query(&format!("INSERT INTO {table} VALUES ($1)"))"#,
            r#"sqlx::query_file!("other.sql")"#,
            r#"sqlx::query(include_str!("other.sql"))"#,
            "sqlx::query(SQL)",
        ] {
            let compact: String = source.split_whitespace().collect();
            assert_eq!(indirect_queries(&compact).len(), 1, "missed: {source}");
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
