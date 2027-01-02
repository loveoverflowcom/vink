//! Parse and reject incompatible selections before any executor is entered.
use crate::api_verify::{ApiDomain, ApiLiveScenario, ApiVerifyScope};
use crate::plan::*;
use crate::verify::{PostgresScope, StaticScope};
pub const HELP: &str = "Scoped workflows (PostgreSQL is attached, never started):
  build api|spa|web|worker|identity|preview|admin [--release] [--plan]
  dev api [--auth none|identity|fixture] [--staff] [--scratch] [--migrate] [--seed] [--plan]
  dev web [--auth none|identity|fixture] [--migrate] [--seed] [--plan]
  dev worker|identity [--migrate] [--plan]
  dev preview [--plan]                 Leptos UI preview, no business services
  api-otp [--outbox DIR] (--handle H | --header-file F [--cookie-name N] | --latest) [--wait S] [--raw]
  verify static [docs|api|tokens|assets|visual|perf|fmt|repo|all] [--plan]
  verify api [--plan [--json]]         headless API verification plan/lane (no WASM, no Chrome)
  verify api contract [--domain D] [--filter NAME] [--plan [--json]]
  verify api pg [--domain D] [--filter NAME] [--plan [--json]]
  verify api live [--scenario S|all] [--plan [--json]]
  verify check OWNER [--target lib|bins|all-targets|api|ssr|hydrate|csr] [--plan]
  verify unit OWNER [--test TARGET] [--filter NAME] [--plan]
  verify postgres [store|app|identity|notifications|lifecycle] [--filter NAME] [--plan]
  verify web [--scenario NAME]... [--capture full|checks] [--release] [--plan]
  verify admin [--plan]                 Vink Admin CSR package and inventory
  verify preview [--plan]               Leptos preview browser regression
  doctor <scoped command above>         check only that command's prerequisites

Rust owners: app, identity, store, xtask, web, notifications, ui, patterns, intl, expressions, markdown,
  preview, web-auth, read-lifecycle, http-negotiation, unix-socket, public-url, admin, media, work-views (alias: work-view-policy). verify unit --test runs one integration target (not postgres).
API domains: all, auth, staff, publication, moderation, reports, discussion, drafts, endorsement, discovery,
  notifications, collections, social.
API live scenarios: all, identity-rpc, staff-session, password-cutover, google-sign-in, two-factor,
  notifications-gateway, notifications-web-push.
PostgreSQL without a selector runs the full lane. --filter applies to owner tests only.
Web scenarios (default run): main (alias), editor-first-draft, editor-chrome, editor, editor-format,
  desk, appearance, reader, discussion, storage, discovery, restart, endorsement, review,
  auth, password (includes google-sign-in), google-sign-in, author-search, publication, notifications.
Web scenarios (only when named): account-deletion, admin-analytics, admin-system, collections,
  evaluator-message, moderator-review, perf-baseline, reputation, return-position, sketches,
  standalone (CSR + API), taxonomy-playground.
--capture checks requires explicit scenarios; it retains functional/a11y/DOM checks.
--plan performs no selected task I/O.
Diff-aware selection (docs/engineering/scoped-workflows.md#lập-kế-hoạch-theo-diff):
  verify changed [--base REV] [--head REV | --worktree] [--only CHECK]... [--expect PLAN_ID] [--pr] [--plan [--json]]
  Default --base origin/develop (never fetched) and worktree scope: merge-base..HEAD, staged,
  unstaged and non-ignored untracked files. --plan reads Git and Cargo manifests only; without it
  the same plan runs, stopping when inputs drift. Exit 0 only when every selected check passed.
Auth defaults to none, independent of .env. fixture requires explicit VINK_DEV_PRINCIPAL.
identity uses native credentials and local mail outbox; no fixture fallback or external mail.
--staff on dev api requires --auth identity and fails closed outside loopback + scratch DBs.
--scratch on dev api --auth identity provisions disposable loopback scratch DBs from VINK_TEST_DATABASE_URL.
Dev defaults to prepared databases: --migrate explicitly migrates selected owners;
--seed explicitly loads App sample data. Ctrl-C stops owned children and keeps logs.
Legacy build/dev/doctor and db commands remain available with their original scope.
";
pub struct Invocation {
    pub plan: Plan,
    pub inspect: bool,
    pub json: bool,
    pub doctor: bool,
}
/// None delegates only known legacy forms to their original dispatcher.
pub fn parse(args: &[&str]) -> Result<Option<Invocation>, String> {
    let (doctor, args) = match args {
        ["doctor", rest @ ..] if !rest.is_empty() => (true, rest),
        _ => (false, args),
    };
    let mut args = args.to_vec();
    let mut inspect = false;
    let mut json = false;
    loop {
        match args.last().copied() {
            Some("--plan") if !inspect => {
                inspect = true;
                args.pop();
            }
            Some("--json") if !json => {
                json = true;
                args.pop();
            }
            _ => break,
        }
    }
    if json && !inspect {
        return Err("--json requires --plan".into());
    }
    if doctor && inspect {
        return Err("doctor and --plan are separate operations".into());
    }
    if !doctor
        && !inspect
        && matches!(
            args.as_slice(),
            ["build"] | ["build", "--release"] | ["dev"] | ["doctor"]
        )
    {
        return Ok(None);
    }
    let mut r = Request {
        operation: Operation::Build,
        target: Target::Api,
        auth: Auth::None,
        staff: false,
        scratch: false,
        release: false,
        migrate: false,
        seed: false,
        scenarios: vec![],
        capture: Capture::Full,
        filter: None,
        test: None,
    };
    let mut i = 2;
    match args.as_slice() {
        [verb @ ("build" | "dev"), target, ..] => {
            r.operation = if *verb == "build" {
                Operation::Build
            } else {
                Operation::Dev
            };
            r.target = match *target {
                "api" => Target::Api,
                "web" => Target::Web,
                "spa" if r.operation == Operation::Build => Target::Spa,
                "worker" => Target::Worker,
                "identity" => Target::Identity,
                "preview" => Target::Preview,
                "admin" if r.operation == Operation::Build => Target::Admin,
                _ => return Err(format!("unknown target `{target}`")),
            };
        }
        ["verify", "api"] => {
            r.operation = Operation::Verify;
            r.target = Target::ApiVerify(ApiVerifyScope::Overview);
            i = 2;
        }
        ["verify", "api", mode, ..] => {
            r.operation = Operation::Verify;
            r.target = Target::ApiVerify(match *mode {
                "contract" => ApiVerifyScope::Contract(ApiDomain::All),
                "pg" => ApiVerifyScope::Pg(ApiDomain::All),
                "live" => ApiVerifyScope::Live(ApiLiveScenario::All),
                _ => {
                    return Err(format!(
                        "unknown verify api mode `{mode}`; expected contract|pg|live"
                    ));
                }
            });
            i = 3;
        }
        ["verify", "static", ..] => {
            r.operation = Operation::Verify;
            r.target = Target::Static(StaticScope::parse(args.get(2).copied().unwrap_or("all"))?);
            i = args.len().min(3);
        }
        ["verify", "check", owner, ..] => {
            r.operation = Operation::Verify;
            r.target = Target::Check(UnitOwner::parse(owner)?, CheckTarget::Default);
            i = 3;
        }
        ["verify", "unit", owner, ..] => {
            r.operation = Operation::Verify;
            r.target = Target::Unit(UnitOwner::parse(owner)?);
            i = 3;
        }
        ["verify", "postgres"] if !doctor && !inspect => return Ok(None),
        ["verify", "postgres", ..] => {
            r.operation = Operation::Verify;
            r.target = Target::Postgres(match args.get(2) {
                Some(owner) => PostgresScope::parse(owner)?,
                None => PostgresScope::Full,
            });
            i = args.len().min(3);
        }
        ["verify", "admin", ..] => {
            r.operation = Operation::Verify;
            r.target = Target::Admin;
        }
        ["verify", "preview", ..] => {
            r.operation = Operation::Verify;
            r.target = Target::Preview;
        }
        ["verify", "web", ..] => {
            r.operation = Operation::Verify;
            r.target = Target::Web;
        }
        _ if doctor || inspect => {
            return Err("expected an explicit scoped command; see --help".into());
        }
        ["build" | "dev", ..] | ["verify", "unit" | "check", ..] => {
            return Err("missing target/owner; see --help".into());
        }
        _ => return Ok(None),
    }
    if json && !matches!(r.target, Target::ApiVerify(_)) {
        return Err("--json is only supported by verify api --plan".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    while i < args.len() {
        let flag = args[i];
        let allow_repeat = flag == "--scenario" && r.target == Target::Web;
        if !allow_repeat && !seen.insert(flag) {
            return Err(format!("duplicate option {flag}"));
        }
        match flag {
            "--release"
                if (r.operation == Operation::Build && r.target != Target::Preview)
                    || (r.operation == Operation::Verify && r.target == Target::Web) =>
            {
                r.release = true
            }
            "--migrate" if r.operation == Operation::Dev && r.target != Target::Preview => {
                r.migrate = true
            }
            "--seed"
                if r.operation == Operation::Dev
                    && matches!(r.target, Target::Api | Target::Web) =>
            {
                r.seed = true
            }
            "--staff" if r.operation == Operation::Dev && r.target == Target::Api => r.staff = true,
            "--scratch" if r.operation == Operation::Dev && r.target == Target::Api => {
                r.scratch = true
            }
            "--auth"
                if r.operation == Operation::Dev
                    && matches!(r.target, Target::Api | Target::Web) =>
            {
                i += 1;
                r.auth = match args.get(i) {
                    Some(&"none") => Auth::None,
                    Some(&"identity") => Auth::Identity,
                    Some(&"fixture") => Auth::Fixture,
                    _ => return Err("--auth needs none|identity|fixture".into()),
                };
            }
            "--domain"
                if matches!(
                    r.target,
                    Target::ApiVerify(ApiVerifyScope::Contract(_) | ApiVerifyScope::Pg(_))
                ) =>
            {
                i += 1;
                let domain = ApiDomain::parse(args.get(i).copied().unwrap_or(""))?;
                r.target = match r.target {
                    Target::ApiVerify(ApiVerifyScope::Contract(_)) => {
                        Target::ApiVerify(ApiVerifyScope::Contract(domain))
                    }
                    Target::ApiVerify(ApiVerifyScope::Pg(_)) => {
                        Target::ApiVerify(ApiVerifyScope::Pg(domain))
                    }
                    _ => unreachable!(),
                };
            }
            "--scenario" if r.operation == Operation::Verify && r.target == Target::Web => {
                i += 1;
                let s = Scenario::parse(args.get(i).copied().unwrap_or(""))?;
                if r.scenarios.contains(&s) {
                    return Err(format!("duplicate scenario {}", s.name()));
                }
                r.scenarios.push(s);
            }
            "--scenario" if matches!(r.target, Target::ApiVerify(ApiVerifyScope::Live(_))) => {
                i += 1;
                let scenario = ApiLiveScenario::parse(args.get(i).copied().unwrap_or(""))?;
                r.target = Target::ApiVerify(ApiVerifyScope::Live(scenario));
            }
            "--capture" if r.operation == Operation::Verify && r.target == Target::Web => {
                i += 1;
                r.capture = Capture::parse(args.get(i).copied().unwrap_or(""))?;
            }
            "--target" => {
                let Target::Check(owner, _) = r.target else {
                    return Err("--target is only supported by verify check".into());
                };
                i += 1;
                let target = args.get(i).ok_or("--target needs a compile target")?;
                r.target = Target::Check(owner, CheckTarget::parse(owner, target)?);
            }
            "--test" if matches!(r.target, Target::Unit(_)) => {
                i += 1;
                let name = args
                    .get(i)
                    .filter(|s| {
                        !s.is_empty()
                            && !s.starts_with('-')
                            && s.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                    })
                    .ok_or("--test needs an integration test target name")?;
                if *name == "postgres" {
                    return Err(
                        "the `postgres` target needs a database: use verify postgres OWNER".into(),
                    );
                }
                r.test = Some((*name).into());
            }
            "--filter"
                if matches!(
                    r.target,
                    Target::Unit(_)
                        | Target::Postgres(PostgresScope::Tests(_))
                        | Target::ApiVerify(ApiVerifyScope::Contract(_) | ApiVerifyScope::Pg(_))
                ) =>
            {
                i += 1;
                let f = args
                    .get(i)
                    .filter(|s| !s.trim().is_empty() && !s.starts_with('-'))
                    .ok_or("--filter needs a nonempty test name")?;
                r.filter = Some((*f).into());
            }
            _ => return Err(format!("unsupported option `{flag}` for this command")),
        }
        i += 1;
    }
    if r.target == Target::Identity {
        r.auth = Auth::Identity;
    }
    if r.staff && r.auth != Auth::Identity {
        return Err("--staff requires --auth identity".into());
    }
    if r.scratch && r.auth != Auth::Identity {
        return Err("--scratch requires --auth identity".into());
    }
    if r.scratch && r.migrate {
        return Err(
            "--scratch already migrates disposable scratch databases; omit --migrate".into(),
        );
    }
    if r.operation == Operation::Verify && r.target == Target::Web && r.scenarios.is_empty() {
        if r.capture == Capture::Checks {
            return Err("--capture checks requires explicit --scenario selectors".into());
        }
        r.scenarios = Scenario::ALL.to_vec();
    }
    Ok(Some(Invocation {
        plan: Plan::resolve(r),
        inspect,
        json,
        doctor,
    }))
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A scenario absent from the help text can only be found by reading the source.
    #[test]
    fn help_lists_every_web_scenario_in_its_group() {
        let listed = |heading: &str| -> std::collections::BTreeSet<&str> {
            let (_, list) = HELP.split_once(heading).expect("the heading is in HELP");
            let (list, _) = list.split_once(".\n").expect("the list ends with a period");
            list.split(',')
                .map(|entry| entry.split_whitespace().next().unwrap())
                .collect()
        };
        let by_default = [Scenario::Main].into_iter().chain(Scenario::ALL);
        let by_default = by_default.map(Scenario::name).collect();
        let only_named = Scenario::selectable()
            .map(Scenario::name)
            .filter(|name| !std::collections::BTreeSet::contains(&by_default, name))
            .collect();
        assert_eq!(listed("Web scenarios (default run):"), by_default);
        assert_eq!(listed("Web scenarios (only when named):"), only_named);
    }

    #[test]
    fn release_web_plan_keeps_the_selected_checks() {
        let plan = parse(&[
            "verify",
            "web",
            "--scenario",
            "perf-baseline",
            "--release",
            "--plan",
        ])
        .unwrap()
        .unwrap()
        .plan;
        assert!(plan.request.release);
        assert!(
            plan.describe()
                .contains("release (wasm-release for bundle)")
        );
        assert_eq!(plan.scenarios, [Scenario::PerfBaseline]);
        assert!(
            !parse(&["verify", "web"])
                .unwrap()
                .unwrap()
                .plan
                .request
                .release
        );
    }

    #[test]
    fn invalid_combinations_and_empty_selectors_are_errors() {
        for args in [
            vec!["dev", "api", "--release"],
            vec!["build", "api", "--auth", "identity"],
            vec!["dev", "worker", "--seed"],
            vec!["verify", "web", "--scenario", ""],
            vec!["verify", "web", "--capture", "checks"],
            vec!["verify", "web", "--scenario", "desk", "--capture", "typo"],
            vec!["verify", "web", "--scenario", "desk", "--scenario", "desk"],
            vec!["verify", "static", "typo"],
            vec!["verify", "static", "tokens", "--filter", "test"],
            vec!["verify", "check", "store", "--target", "hydrate"],
            vec!["verify", "check", "xtask", "--target", "lib"],
            vec!["verify", "check", "typo"],
            vec!["verify", "postgres", "typo"],
            vec!["verify", "postgres", "ui"],
            vec!["verify", "postgres", "lifecycle", "--filter", "recovery"],
            vec!["verify", "postgres", "store", "--filter", "--ignored"],
            vec!["verify", "postgres", "store", "--filter", " "],
            vec!["verify", "web", "--scenario", "typo"],
            vec!["verify", "unit", "app", "--filter", ""],
            vec!["dev", "api", "--auth", "fixture", "--auth", "none"],
            vec!["build", "preview", "--release"],
            vec!["dev", "preview", "--migrate"],
            vec!["verify", "unit", "app", "--test", "postgres"],
            vec!["verify", "unit", "app", "--test", ""],
            vec!["verify", "unit", "app", "--test", "--filter"],
            vec!["verify", "unit", "app", "--test", "a", "--test", "b"],
            vec!["verify", "check", "app", "--test", "ssr_boundary"],
            vec!["verify", "postgres", "app", "--test", "ssr_boundary"],
        ] {
            assert!(parse(&args).is_err(), "{args:?}");
        }
    }
    #[test]
    fn rust_selectors_resolve_only_the_requested_scope() {
        type Case<'a> = (&'a [&'a str], &'a [Tool], &'a [&'a str], &'a str);
        let cases: &[Case<'_>] = &[
            (
                &["verify", "static", "docs"],
                &[Tool::Rust],
                &[],
                "checks::docs",
            ),
            (
                &["verify", "check", "web", "--target", "hydrate"],
                &[Tool::Rust, Tool::WasmTarget],
                &[],
                "--target wasm32-unknown-unknown --features hydrate",
            ),
            (
                &["verify", "check", "web", "--target", "csr"],
                &[Tool::Rust, Tool::WasmTarget],
                &[],
                "--target wasm32-unknown-unknown --features csr",
            ),
            (
                &["verify", "unit", "web", "--filter", "endorsement"],
                &[Tool::Rust],
                &[],
                "-p vink-web --lib --features ssr -- endorsement",
            ),
            (
                &["verify", "check", "app", "--target", "api"],
                &[Tool::Rust],
                &[],
                "--bin vink-app --no-default-features",
            ),
            (
                &["verify", "unit", "expressions", "--filter", "candidate"],
                &[Tool::Rust],
                &[],
                "-p vink-expressions --lib -- candidate",
            ),
            (
                &[
                    "verify",
                    "unit",
                    "app",
                    "--test",
                    "ssr_boundary",
                    "--filter",
                    "reader",
                ],
                &[Tool::Rust],
                &[],
                "-p vink-app --test ssr_boundary -- reader",
            ),
            (
                &["verify", "unit", "work-views"],
                &[Tool::Rust],
                &[],
                "-p vink-work-view-policy --lib --",
            ),
            (
                &["verify", "unit", "media"],
                &[Tool::Rust],
                &[],
                "-p vink-media --lib --",
            ),
            (
                &["verify", "postgres", "store", "--filter", "fresh_database"],
                &[Tool::Rust],
                &["VINK_TEST_DATABASE_URL"],
                "-p vink-store-postgres --test postgres -- fresh_database",
            ),
            (
                &["verify", "postgres", "lifecycle"],
                &[Tool::Rust, Tool::Psql, Tool::PgBackup],
                &["VINK_TEST_DATABASE_URL"],
                "provision::verify",
            ),
        ];
        for (args, tools, databases, command) in cases {
            let plan = parse(args).unwrap().unwrap().plan;
            assert_eq!(&plan.tools, tools, "{args:?}");
            assert_eq!(&plan.databases, databases, "{args:?}");
            assert!(
                plan.artifacts.is_empty() && plan.services.is_empty(),
                "{args:?}"
            );
            assert!(plan.describe().contains(command), "{}", plan.describe());
        }
    }

    #[test]
    fn full_postgres_keeps_the_legacy_entrypoint_and_all_owners() {
        assert!(parse(&["verify", "postgres"]).unwrap().is_none());
        let plan = parse(&["verify", "postgres", "--plan"])
            .unwrap()
            .unwrap()
            .plan;
        for package in [
            "vink-app",
            "vink-store-postgres",
            "vink-identity",
            "vink-notifications",
        ] {
            assert!(
                plan.describe()
                    .contains(&format!("-p {package} --test postgres"))
            );
        }
        assert!(plan.describe().contains("provision::verify"));
    }

    #[test]
    fn main_expands_once_and_restart_has_its_own_setup() {
        let plan = parse(&[
            "verify",
            "web",
            "--scenario",
            "restart",
            "--scenario",
            "storage",
            "--scenario",
            "main",
        ])
        .unwrap()
        .unwrap()
        .plan;
        let mut expected: Vec<_> = Scenario::ALL.into_iter().filter(|s| s.in_main()).collect();
        expected.push(Scenario::Restart);
        assert_eq!(plan.scenarios, expected);
        assert_eq!(
            plan.scenarios
                .iter()
                .filter(|s| **s == Scenario::Storage)
                .count(),
            1
        );
        assert!(!plan.artifacts.contains(&Artifact::Identity));
        let restart = parse(&[
            "verify",
            "web",
            "--scenario",
            "restart",
            "--capture",
            "checks",
        ])
        .unwrap()
        .unwrap()
        .plan;
        assert_eq!(restart.scenarios, [Scenario::Restart]);
        assert!(restart.describe().contains("restart-prepare"));
        assert!(restart.describe().contains("PNG/visual evidence NOT_RUN"));
        assert_eq!(
            parse(&["verify", "web"]).unwrap().unwrap().plan.scenarios,
            Scenario::ALL
        );
    }

    #[test]
    fn inspection_and_doctor_share_the_execution_plan() {
        let p = parse(&["dev", "api", "--auth", "identity"])
            .unwrap()
            .unwrap()
            .plan;
        assert_eq!(
            p,
            parse(&["dev", "api", "--auth", "identity", "--plan"])
                .unwrap()
                .unwrap()
                .plan
        );
        assert_eq!(
            p,
            parse(&["doctor", "dev", "api", "--auth", "identity"])
                .unwrap()
                .unwrap()
                .plan
        );
        assert!(parse(&["dev"]).unwrap().is_none());
    }

    #[test]
    fn verify_api_and_dev_staff_selectors_parse_and_reject_invalid_options() {
        let overview = parse(&["verify", "api", "--plan", "--json"])
            .unwrap()
            .unwrap();
        assert!(overview.inspect && overview.json);
        assert_eq!(
            overview.plan.request.target,
            Target::ApiVerify(ApiVerifyScope::Overview)
        );
        assert!(!overview.plan.tools.contains(&Tool::Chrome));
        assert!(!overview.plan.tools.contains(&Tool::WasmTarget));

        let contract = parse(&[
            "verify", "api", "contract", "--domain", "auth", "--filter", "sign_in", "--plan",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(
            contract.plan.request.target,
            Target::ApiVerify(ApiVerifyScope::Contract(ApiDomain::Auth))
        );
        assert_eq!(contract.plan.request.filter.as_deref(), Some("sign_in"));
        assert!(contract.plan.databases.is_empty());

        let pg = parse(&["verify", "api", "pg", "--domain", "staff"])
            .unwrap()
            .unwrap()
            .plan;
        assert_eq!(
            pg.request.target,
            Target::ApiVerify(ApiVerifyScope::Pg(ApiDomain::Staff))
        );
        assert_eq!(pg.databases, [crate::TEST_DATABASE_URL]);

        let live = parse(&["verify", "api", "live", "--scenario", "staff-session"])
            .unwrap()
            .unwrap()
            .plan;
        assert_eq!(
            live.request.target,
            Target::ApiVerify(ApiVerifyScope::Live(ApiLiveScenario::StaffSession))
        );
        assert_eq!(
            live.artifacts,
            [Artifact::App, Artifact::Identity, Artifact::Worker]
        );
        assert_eq!(live.tools, [Tool::Rust, Tool::Psql]);

        let staff_dev = parse(&["dev", "api", "--auth", "identity", "--staff", "--plan"])
            .unwrap()
            .unwrap()
            .plan;
        assert!(staff_dev.request.staff && !staff_dev.request.scratch);
        assert!(staff_dev.describe().contains("fail-closed loopback"));

        let staff_scratch = parse(&[
            "dev",
            "api",
            "--auth",
            "identity",
            "--staff",
            "--scratch",
            "--seed",
            "--plan",
        ])
        .unwrap()
        .unwrap()
        .plan;
        assert!(staff_scratch.request.staff && staff_scratch.request.scratch);
        assert_eq!(staff_scratch.databases, [crate::TEST_DATABASE_URL]);

        for bad in [
            vec!["verify", "api", "--json"],
            vec!["verify", "api", "typo"],
            vec!["verify", "api", "contract", "--domain", "typo"],
            vec!["verify", "api", "contract", "--domain", ""],
            vec!["verify", "api", "pg", "--scenario", "staff-session"],
            vec!["verify", "api", "live", "--scenario", "typo"],
            vec!["verify", "api", "live", "--domain", "auth"],
            vec!["verify", "api", "live", "--filter", "foo"],
            vec![
                "verify",
                "api",
                "live",
                "--scenario",
                "staff-session",
                "--scenario",
                "all",
            ],
            vec!["dev", "api", "--staff"],
            vec!["dev", "api", "--auth", "fixture", "--staff"],
            vec!["dev", "web", "--auth", "identity", "--staff"],
            vec!["dev", "api", "--auth", "identity", "--scratch", "--migrate"],
            vec!["dev", "api", "--plan", "--json"],
        ] {
            assert!(parse(&bad).is_err(), "expected error for {bad:?}");
        }
    }
}
