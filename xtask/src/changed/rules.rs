//! Conservative owner/path registry. Facts about crate edges, compile inputs, CSS imports,
//! Kani modules and browser-fixture imports come from `graph`; this file only names which
//! existing xtask selector owns each kind of input. An input no rule claims broadens to every
//! regression lane instead of selecting nothing.
use super::graph::{Graph, Package};
use crate::plan::{CheckTarget, Scenario, UnitOwner};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub reasons: BTreeSet<String>,
    pub paths: BTreeSet<String>,
}

impl Entry {
    fn note(&mut self, reason: &str, path: &str) {
        self.reasons.insert(reason.to_string());
        self.paths.insert(path.to_string());
    }
}

/// Every lane CI runs, plus the explicit Web opt-ins. Used for unknown or repository-wide
/// inputs; the merged Web command and the release performance pair are added separately.
pub const BROAD: [&str; 8] = [
    "verify admin",
    "verify quick",
    "verify discussion",
    "verify expressions",
    "verify kani",
    "verify postgres",
    "verify preview",
    "ui-preview cmp verify",
];

#[derive(Debug, Default)]
pub struct Selection {
    /// `verify changed --pr`: the Web scenarios a pull request waits for. The rest are deferred
    /// to the run on `develop`. Every other lane and any fallback stay as in the full plan.
    pr: bool,
    checks: BTreeMap<String, Entry>,
    scenarios: BTreeMap<&'static str, Entry>,
    deferred: BTreeMap<&'static str, Entry>,
    pub owners: BTreeMap<String, BTreeSet<String>>,
    pub unknown: BTreeSet<String>,
    pub fallback: BTreeMap<String, BTreeSet<String>>,
    pub manual: BTreeMap<String, Entry>,
    pub artifacts: BTreeMap<String, Entry>,
    /// Boundaries deliberately not selected, with the condition that would select them.
    pub consumers: BTreeMap<String, Entry>,
}

impl Selection {
    pub fn for_pr(pr: bool) -> Self {
        Self {
            pr,
            ..Self::default()
        }
    }

    pub fn add(&mut self, cmd: &str, reason: &str, path: &str) {
        self.checks
            .entry(cmd.into())
            .or_default()
            .note(reason, path);
    }

    pub fn scenario(&mut self, scenario: Scenario, reason: &str, path: &str) {
        // The focused Staff replay is already part of publication. A broad diff should
        // keep that full journey and never schedule the same browser phase twice.
        let scenario = match scenario {
            Scenario::AdminSystem => Scenario::Publication,
            other => other,
        };
        let names: Vec<_> = if scenario == Scenario::Main {
            Scenario::ALL
                .into_iter()
                .filter(|s| s.in_main())
                .map(Scenario::name)
                .collect()
        } else {
            vec![scenario.name()]
        };
        for name in names {
            self.scenarios.entry(name).or_default().note(reason, path);
        }
    }

    fn scenarios(&mut self, list: &[Scenario], reason: &str, path: &str) {
        for scenario in list {
            self.scenario(*scenario, reason, path);
        }
    }

    /// Affected, but not what this change edits: a pull request leaves these to `develop`.
    fn later(&mut self, list: &[Scenario], reason: &str, path: &str) {
        if !self.pr {
            return self.scenarios(list, reason, path);
        }
        for scenario in list {
            self.deferred
                .entry(scenario.name())
                .or_default()
                .note(reason, path);
        }
    }

    /// Scenarios this plan left to `develop`, without the ones another path selected.
    pub fn deferred(&self) -> BTreeMap<&'static str, &Entry> {
        let runs = |name: &str| {
            self.scenarios.contains_key(name)
                // The CLI adds the Google phase to every password run.
                || (name == Scenario::GoogleSignIn.name()
                    && self.scenarios.contains_key(Scenario::Password.name()))
        };
        self.deferred
            .iter()
            .filter(|(name, _)| !runs(name))
            .map(|(name, entry)| (*name, entry))
            .collect()
    }

    /// An input shared by every Web route. A pull request runs the core journeys.
    fn web_all(&mut self, reason: &str, path: &str) {
        if !self.pr {
            return self.web_every(reason, path);
        }
        self.scenarios(&PR_CORE, reason, path);
        let rest: Vec<_> = Scenario::selectable()
            .filter(|s| !matches!(s, Scenario::Main | Scenario::AdminSystem))
            .filter(|s| !PR_CORE.contains(s))
            .collect();
        self.later(&rest, reason, path);
    }

    /// Every functional Web scenario; release performance stays explicit.
    fn web_every(&mut self, reason: &str, path: &str) {
        for scenario in Scenario::selectable().filter(|s| {
            !matches!(
                s,
                Scenario::Main | Scenario::PerfBaseline | Scenario::ReturnPosition
            )
        }) {
            self.scenario(scenario, reason, path);
        }
    }

    /// Every scenario with a real Identity process. A pull request runs the sign-in journeys.
    fn identity_web(&mut self, reason: &str, path: &str) {
        self.scenarios(&SIGN_IN, reason, path);
        let rest: Vec<_> = Scenario::selectable()
            .filter(|s| s.identity() && *s != Scenario::AdminSystem && !SIGN_IN.contains(s))
            .collect();
        self.later(&rest, reason, path);
    }

    /// The scenarios whose phases call a changed browser module, the module's own entry first.
    /// A pull request runs the closest ones: the module's own scenarios before those that only
    /// import it, and the default lane before opt-ins that need another build.
    fn module(&mut self, own: &[Scenario], calls: &[(Vec<Scenario>, String)], path: &str) {
        let all: Vec<_> = calls.iter().flat_map(|(s, _)| s).copied().collect();
        let default = |list: &[Scenario]| -> Vec<Scenario> {
            let mut list = list.to_vec();
            list.retain(|s| Scenario::ALL.contains(s));
            list
        };
        let now = [default(own), own.to_vec(), default(&all), all.clone()]
            .into_iter()
            .find(|list| !list.is_empty())
            .unwrap_or_default();
        for (scenarios, via) in calls {
            for scenario in scenarios {
                if now.contains(scenario) {
                    self.scenario(*scenario, via, path);
                } else {
                    self.later(&[*scenario], via, path);
                }
            }
        }
    }

    pub fn owner(&mut self, path: &str, owner: &str) {
        self.owners
            .entry(path.into())
            .or_default()
            .insert(owner.into());
    }

    fn manual(&mut self, what: &str, reason: &str, path: &str) {
        self.manual
            .entry(what.into())
            .or_default()
            .note(reason, path);
    }

    fn artifact(&mut self, what: &str, reason: &str, path: &str) {
        self.artifacts
            .entry(what.into())
            .or_default()
            .note(reason, path);
    }

    fn consumer(&mut self, check: &str, reason: &str, path: &str) {
        self.consumers
            .entry(check.into())
            .or_default()
            .note(reason, path);
    }

    /// Broad selection also compiles and tests every workspace owner directly: integration
    /// targets and the `api` variant are outside `verify quick`.
    pub fn expand_broad(&mut self, g: &Graph) {
        if self.fallback.is_empty() {
            return;
        }
        let paths: Vec<String> = self.fallback.values().flatten().cloned().collect();
        for package in &g.packages {
            for path in &paths {
                direct(self, Some(package), path, "fallback: every workspace owner");
            }
        }
    }

    pub fn fallback(&mut self, reason: &str, path: &str) {
        self.fallback
            .entry(reason.into())
            .or_default()
            .insert(path.into());
        let why = format!("fallback: {reason}");
        for cmd in BROAD {
            self.add(cmd, &why, path);
        }
        self.web_every(&why, path);
        self.scenarios(&RELEASE, &why, path);
        self.manual(
            "review opt-in, native, formal-bound and release obligations in the feature map",
            &why,
            path,
        );
    }

    /// Keep the default lane, opt-in hydrate, standalone API-only and release
    /// performance variants distinct, even when they visit the same routes.
    pub fn commands(&self) -> BTreeMap<String, Entry> {
        let mut out = self.checks.clone();
        let mut merge = |cmd: String, names: &[&str]| {
            let entry = out.entry(cmd).or_default();
            for name in names {
                if let Some(e) = self.scenarios.get(name) {
                    for reason in &e.reasons {
                        entry.reasons.insert(format!("{name}: {reason}"));
                    }
                    entry.paths.extend(e.paths.iter().cloned());
                }
            }
        };
        let picked = |filter: &dyn Fn(Scenario) -> bool| -> Vec<&'static str> {
            Scenario::selectable()
                .filter(|s| *s != Scenario::Main && filter(*s))
                .map(Scenario::name)
                .filter(|n| self.scenarios.contains_key(n))
                .collect()
        };
        let dev = picked(&|s| Scenario::ALL.contains(&s));
        let mut hydrate = picked(&Scenario::isolated_hydrate);
        hydrate.sort_unstable();
        let perf = picked(&|s| matches!(s, Scenario::PerfBaseline | Scenario::ReturnPosition));
        for (names, suffix, default_lane) in [
            (&dev, "", dev.len() == Scenario::ALL.len()),
            (&hydrate, "", false),
            (&perf, " --release", false),
        ] {
            if names.is_empty() {
                continue;
            }
            if default_lane {
                merge("verify web".into(), names);
            } else {
                // Password already expands to Google. Keep both reasons in the merged check.
                let flags: Vec<_> = names
                    .iter()
                    .filter(|&&name| {
                        name != Scenario::GoogleSignIn.name()
                            || !names.contains(&Scenario::Password.name())
                    })
                    .map(|n| format!("--scenario {n}"))
                    .collect();
                merge(format!("verify web {}{suffix}", flags.join(" ")), names);
            }
        }
        for name in picked(&|s| {
            !Scenario::ALL.contains(&s)
                && !s.isolated_hydrate()
                && !matches!(s, Scenario::PerfBaseline | Scenario::ReturnPosition)
        }) {
            merge(format!("verify web --scenario {name}"), &[name]);
        }
        out
    }
}

/// Commands that a broader selected command already executes with the same or stronger
/// assertions. The broader command keeps the reasons of the subsumed one.
pub fn subsumed(commands: &BTreeMap<String, Entry>) -> BTreeMap<String, &'static str> {
    let mut out = BTreeMap::new();
    for cmd in commands.keys() {
        let words: Vec<_> = cmd.split_ascii_whitespace().collect();
        let by = match words.as_slice() {
            // quick: workspace clippy -D warnings over all targets with default features,
            // the three WASM configurations, workspace lib/bins tests, App doctests, the SSR
            // boundary test and every static step including docs.
            ["verify", "static", _] => Some("verify quick"),
            ["verify", "api", "contract", ..] => Some("verify quick"),
            ["verify", "check", _, "--target", t] if *t != "api" => Some("verify quick"),
            ["verify", "unit", _] => Some("verify quick"),
            ["verify", "unit", "app", "--test", "ssr_boundary"] => Some("verify quick"),
            ["verify", "postgres", _] => Some("verify postgres"),
            _ => None,
        };
        if let Some(by) = by
            && commands.contains_key(by)
        {
            out.insert(cmd.clone(), by);
        }
    }
    out
}

/// Web journeys a pull request always runs for an input shared by the whole product.
const PR_CORE: [Scenario; 8] = [
    Scenario::Reader,
    Scenario::Discussion,
    Scenario::Appearance,
    Scenario::Desk,
    Scenario::Editor,
    Scenario::Storage,
    Scenario::Discovery,
    Scenario::Endorsement,
];
const SIGN_IN: [Scenario; 3] = [Scenario::Auth, Scenario::Password, Scenario::GoogleSignIn];
/// Release performance pair: the only scenarios with the optimized split bundle and its budget.
const RELEASE: [Scenario; 2] = [Scenario::PerfBaseline, Scenario::ReturnPosition];
/// Editor journeys beside the core `editor` phase.
const EDITOR_AREA: &[Scenario] = &[
    Scenario::EditorFirstDraft,
    Scenario::EditorChrome,
    Scenario::EditorFormat,
    Scenario::Restart,
];

/// Path prefixes under `apps/vink-web/src/` and the scenarios that own the journey besides
/// `PR_CORE`, following docs/engineering/feature-map.md. All matching rows apply. A file with
/// no row runs the core journeys in a pull request and everything on `develop`.
#[rustfmt::skip]
pub const WEB_AREAS: &[(&str, &[Scenario])] = {
    use Scenario as S;
    &[
        ("account", &SIGN_IN),
        ("account/forms/deletion.rs", &[S::AccountDeletion]),
        ("api/auth.rs", &SIGN_IN),
        ("session.rs", &SIGN_IN),
        ("contract/proto/auth.rs", &SIGN_IN),
        ("contract/proto/generated/vink.product.auth.", &SIGN_IN),
        ("pages/me.rs", &SIGN_IN),
        ("pages/profile", &[S::Password]),
        ("contract/profile.rs", &[S::Password]),
        ("contract/proto/generated/vink.product.profile.", &[S::Password]),
        ("desk_state.rs", EDITOR_AREA),
        ("document", EDITOR_AREA),
        ("editor.rs", EDITOR_AREA),
        ("tag_state.rs", EDITOR_AREA),
        ("image_upload.rs", EDITOR_AREA),
        ("api/draft_images.rs", EDITOR_AREA),
        ("pages/desk.rs", EDITOR_AREA),
        ("pages/desk/controls.rs", EDITOR_AREA),
        ("pages/desk/images.rs", EDITOR_AREA),
        ("pages/desk/leaving.rs", EDITOR_AREA),
        ("pages/desk/outline.rs", EDITOR_AREA),
        ("pages/desk/panel.rs", EDITOR_AREA),
        ("pages/desk/prompts.rs", EDITOR_AREA),
        // Sending for review starts with a save.
        ("pages/desk/saving.rs", EDITOR_AREA),
        ("pages/desk/saving.rs", &[S::Publication]),
        ("pages/save_status.rs", EDITOR_AREA),
        ("pages/work_info.rs", EDITOR_AREA),
        ("publication_state.rs", &[S::Publication]),
        ("pages/publication.rs", &[S::Publication]),
        ("pages/draft_read.rs", &[S::Publication]),
        ("contract/publication.rs", &[S::Publication]),
        ("contract/proto/generated/vink.product.publication.", &[S::Publication]),
        ("pages/desk_review.rs", &[S::Review]),
        ("pages/public_tags.rs", &[S::Review]),
        ("pages/submitted_revision.rs", &[S::Review]),
        ("pages/work_deletion.rs", &[S::Review]),
        ("pages/moderation", &[S::ModeratorReview]),
        ("api/work_cases.rs", &[S::ModeratorReview]),
        ("contract/work_cases.rs", &[S::ModeratorReview]),
        ("contract/proto/work_cases.rs", &[S::ModeratorReview]),
        ("contract/proto/generated/vink.product.moderation.", &[S::Review, S::ModeratorReview]),
        ("discussion_", &[S::Auth]),
        ("pages/discussion", &[S::Auth]),
        ("notifications", &[S::Notifications]),
        ("contract/proto/generated/vink.product.notifications.", &[S::Notifications]),
        ("follow_state.rs", &[S::AuthorSearch]),
        ("contract/follow.rs", &[S::AuthorSearch]),
        ("contract/proto/generated/vink.product.follow.", &[S::AuthorSearch]),
        ("pages/follow", &[S::AuthorSearch]),
        ("pages/handle.rs", &[S::AuthorSearch]),
        ("pages/author_discovery", &[S::AuthorSearch]),
        ("pages/discovery/feed", &[S::AuthorSearch]),
        ("pages/discovery/navigation.rs", &[S::AuthorSearch]),
        ("pages/discovery/results.rs", &[S::AuthorSearch]),
        ("pages/discovery/return_position.rs", &[S::AuthorSearch]),
        ("pages/discovery/search.rs", &[S::AuthorSearch]),
        ("pages/discovery/work_row.rs", &[S::AuthorSearch]),
        ("api/sketches.rs", &[S::Sketches, S::Standalone]),
        ("contract/sketches.rs", &[S::Sketches, S::Standalone]),
        ("pages/sketch", &[S::Sketches, S::Standalone]),
        ("sketches.rs", &[S::Sketches, S::Standalone]),
        ("api/collections.rs", &[S::Collections]),
        ("contract/collections.rs", &[S::Collections]),
        ("contract/proto/generated/vink.product.collections.", &[S::Collections]),
        ("pages/collections", &[S::Collections]),
        ("contract/reputation.rs", &[S::Reputation]),
        ("contract/proto/generated/vink.product.reputation.", &[S::Reputation]),
        ("pages/reputation", &[S::Reputation]),
        ("saved_state.rs", &[S::Standalone]),
        ("pages/saved_", &[S::Standalone]),
        ("contract/proto/generated/vink.product.saved_works.", &[S::Standalone]),
        ("reading_language.rs", &[S::Standalone]),
        ("shell/language.rs", &[S::Standalone]),
    ]
};

const WORKSPACE_FILES: [&str; 6] = [
    "Cargo.lock",
    "Cargo.toml",
    "rust-toolchain.toml",
    "rust-toolchain",
    ".gitignore",
    ".gitattributes",
];
const DOC_DIRS: [&str; 4] = ["docs/", ".agents/", ".claude/", ".codex/"];
const EDITOR_DIR: &str = "apps/vink-web/editor/";
/// Reproducible measurement scripts of the App (`services/vink-app/bench/`), run by hand.
const BENCH_DIR: &str = "services/vink-app/bench/";
/// Writes the image test corpus of the media crate, run by hand. The corpus itself is a
/// compile input of the crate's tests.
const IMAGE_CORPUS_GENERATOR: &str = "services/vink-media/fixtures/image_corpus.py";
/// Image preparation (#1218) behind the Editor. Its codec contract in Chrome and Firefox runs by hand,
/// like the measurement of typing during a burst.
const IMAGE_PREPARER_DIR: &str = "apps/vink-web/editor/src/images/";
const IMAGE_PREPARER_TEST: &str = "apps/vink-web/e2e/image-prepare.test.mjs";
const IMAGE_PREPARER_BURST: &str = "apps/vink-web/e2e/image-prepare-burst.mjs";
/// The picture journey in Safari on a booted simulator, which only a Mac with Xcode has (#1223).
const IMAGE_SAFARI: &str = "apps/vink-web/e2e/image-safari.mjs";
const EMPTY_ARTWORK_DIR: &str = "apps/vink-web/assets/empty/";
/// CHOICE-01 B of #1123: Rust routes and the Edge Worker match one URL fixture. The Worker's
/// Node oracle has no xtask selector, and `dev-server.mjs` imports the Worker's handlers.
const EDGE_WORKER: &str = "infra/cloudflare/production/worker.mjs";
const EDGE_WORKER_TEST: &str = "infra/cloudflare/production/worker.test.mjs";
const CANONICAL_URL_FIXTURES: &str = "docs/architecture/canonical-urls-fixtures.json";
/// Second factor across the real App and Identity (#1468, #1470). Only this live scenario runs the
/// harness and both reset fixtures, and no lane or CI job calls it.
pub const TWO_FACTOR_LIVE: &str =
    "verify api live --scenario two-factor on a scratch PostgreSQL (no lane or CI job runs it)";
pub const TWO_FACTOR_SOURCES: [&str; 9] = [
    "services/vink-app/examples/reset_fixture.rs",
    "services/vink-app/src/http/auth/factors",
    "services/vink-app/src/identity/client/factor",
    "services/vink-identity/examples/reset_fixture.rs",
    "services/vink-identity/src/accounts/factors",
    "services/vink-identity/src/factor_keys.rs",
    "services/vink-identity/src/http/factor",
    "services/vink-identity/src/totp.rs",
    "xtask/src/identity/two_factor.py",
];
/// Leptos host of the Preview app (`apps/vink-preview`, #552).
const PREVIEW_DIR: &str = "apps/vink-preview/leptos/";
/// Gradle projects of `ui-preview cmp verify` (packages/ui-system/cmp/settings.gradle.kts maps
/// the Preview app's `:preview` outside its own directory).
const CMP_DIRS: [&str; 2] = ["packages/ui-system/cmp/", "apps/vink-preview/cmp/"];
/// The mobile product's `:core`/`:shared`, hosted by the same Gradle build (#1054).
const MOBILE_DIR: &str = "apps/vink-mobile/";
const SHARED_UI_DIR: &str = "packages/ui-system/shared/";

/// Browser fixture modules imported by `browser-smoke.mjs`, mapped to the scenarios whose
/// phases call them (derived from the dispatcher and `web.rs`), plus manual phases with
/// distinct assertions or setup. Helper modules map through their importers. An unregistered
/// module with no registered caller broadens to the full Web lane.
#[rustfmt::skip]
pub const BROWSER_MODULES: &[(&str, &[Scenario], &[&str])] = {
    use Scenario as S;
    &[
        // standaloneDiscussionReply calls captureRequest directly. Other uses map via importers.
        ("apps/vink-preview/leptos/e2e/taxonomy-playground.mjs", &[S::TaxonomyPlayground], &[]),
        // The dispatcher chooses a theme or text size itself in these two. Other uses map via importers.
        ("apps/vink-web/e2e/appearance-menu.mjs", &[S::Appearance, S::EditorFormat], &[]),
        ("apps/vink-web/e2e/auth-browser-network.mjs", &[S::Standalone], &[]),
        ("apps/vink-web/e2e/avatar-picker-smoke.mjs", &[S::Password, S::Standalone], &[]),
        ("apps/vink-web/e2e/auth-password-smoke.mjs", &[S::Auth, S::Password, S::Standalone, S::AccountDeletion], &[]),
        ("apps/vink-web/e2e/staff-session.mjs", &[S::Review, S::Publication, S::Collections, S::EvaluatorMessage], &[]),
        ("apps/vink-web/e2e/auth-smoke.mjs", &[S::Auth], &[]),
        ("apps/vink-web/e2e/google-sign-in-smoke.mjs", &[S::GoogleSignIn], &[]),
        ("apps/vink-web/e2e/author-search-smoke.mjs", &[S::AuthorSearch], &[]),
        ("apps/vink-web/e2e/author-works-smoke.mjs", &[S::Desk], &[]),
        ("apps/vink-web/e2e/sketches-smoke.mjs", &[S::Sketches, S::Standalone], &[]),
        ("apps/vink-web/e2e/collections-smoke.mjs", &[S::Collections], &[]),
        ("apps/vink-web/e2e/desk-empty-smoke.mjs", &[S::Desk], &["desk-empty-context"]),
        ("apps/vink-web/e2e/desk-lifecycle.mjs", &[S::Desk], &["desk-empty-context"]),
        ("apps/vink-web/e2e/desk-startup.mjs", &[], &["desk-startup"]),
        ("apps/vink-web/e2e/discovery-chip-geometry.mjs", &[], &["discovery-chip-geometry"]),
        ("apps/vink-web/e2e/discovery-return-position.mjs", &[S::ReturnPosition], &[]),
        ("apps/vink-web/e2e/discovery-smoke.mjs", &[S::Discovery, S::Reader], &[]),
        ("apps/vink-web/e2e/document-budget.mjs", &[], &["document-budget", "reader-document-budget"]),
        ("apps/vink-web/e2e/document.mjs", &[S::Reader, S::Editor, S::EditorChrome, S::EditorFormat], &[]),
        ("apps/vink-web/e2e/draft-pagination-smoke.mjs", &[S::Desk], &[]),
        ("apps/vink-web/e2e/editor-autosave.mjs", &[S::Editor, S::EditorChrome, S::Restart], &[]),
        ("apps/vink-web/e2e/editor-core-contracts.mjs", &[S::EditorFormat], &[]),
        ("apps/vink-web/e2e/editor-desk-regressions.mjs", &[S::EditorFirstDraft, S::EditorFormat], &[]),
        ("apps/vink-web/e2e/editor-images-smoke.mjs", &[S::EditorFirstDraft, S::EditorChrome], &[]),
        ("apps/vink-web/e2e/editor-markdown-budget.mjs", &[S::EditorFormat], &[]),
        ("apps/vink-web/e2e/editor-panel.mjs", &[S::Editor, S::EditorFormat, S::Restart], &[]),
        ("apps/vink-web/e2e/editor-paper-first-smoke.mjs", &[S::EditorChrome, S::EditorFormat], &[]),
        ("apps/vink-web/e2e/editor-writing-smoke.mjs", &[S::EditorChrome], &[]),
        ("apps/vink-web/e2e/endorsement-smoke.mjs", &[S::Discussion, S::Endorsement], &[]),
        ("apps/vink-web/e2e/evaluator-message.mjs", &[S::EvaluatorMessage], &[]),
        ("apps/vink-web/e2e/image-acceptance-smoke.mjs", &[S::EditorFirstDraft, S::EditorChrome, S::Publication], &[]),
        ("apps/vink-web/e2e/image-editor-cost.mjs", &[], &["editor-images-cost"]),
        ("apps/vink-web/e2e/moderator-review-smoke.mjs", &[S::ModeratorReview], &[]),
        ("apps/vink-web/e2e/legal-smoke.mjs", &[S::Appearance, S::Standalone], &[]),
        ("apps/vink-web/e2e/markdown-reader-smoke.mjs", &[S::Review], &[]),
        ("apps/vink-web/e2e/notifications-smoke.mjs", &[S::Notifications], &[]),
        // draftDashboard uses Wire directly after a lost save response. Other Wire users map via imports.
        ("apps/vink-web/e2e/page-wire.mjs", &[S::Desk], &["desk-empty-context"]),
        ("apps/vink-web/e2e/web-push-smoke.mjs", &[S::Notifications], &[]),
        ("apps/vink-web/e2e/web-push-release.mjs", &[], &["web-push-startup"]),
        ("apps/vink-web/e2e/public-storage-smoke.mjs", &[S::Storage], &[]),
        ("apps/vink-web/e2e/canonical-urls-smoke.mjs", &[S::Appearance, S::Standalone, S::Publication], &[]),
        ("apps/vink-web/e2e/admin-members-smoke.mjs", &[S::Publication], &[]),
        ("apps/vink-web/e2e/admin-moderation-smoke.mjs", &[S::Publication], &[]),
        ("apps/vink-web/e2e/admin-feedback-smoke.mjs", &[S::Publication], &[]),
        ("apps/vink-web/e2e/admin-system-smoke.mjs", &[S::Publication], &[]),
        ("apps/vink-web/e2e/admin-analytics-smoke.mjs", &[S::AdminAnalytics], &[]),
        ("apps/vink-web/e2e/publication-author-smoke.mjs", &[S::Publication], &[]),
        ("apps/vink-web/e2e/auth-r3-smoke.mjs", &[S::Auth, S::Password, S::Standalone], &[]),
        ("apps/vink-web/e2e/comment-rich-smoke.mjs", &[S::Auth], &[]),
        ("apps/vink-web/e2e/comment-budget.mjs", &[S::Auth], &[]),
        ("apps/vink-web/e2e/protobuf-request.mjs", &[S::Discussion], &[]),
        ("apps/vink-web/e2e/reader-auth-smoke.mjs", &[S::Auth], &[]),
        // The discussion retry measures layout directly in the dispatcher. Other calls map via imports.
        ("apps/vink-web/e2e/reader-layout.mjs", &[S::Discussion], &[]),
        ("apps/vink-web/e2e/reader-containment.mjs", &[], &["reader-containment"]),
        ("apps/vink-web/e2e/reader-intent-cost.mjs", &[], &["reader-intent-cost"]),
        ("apps/vink-web/e2e/reputation-smoke.mjs", &[S::Reputation], &[]),
        ("apps/vink-web/e2e/reader-ssr-boundary.mjs", &[S::Reader], &["reader-guest-history"]),
        ("apps/vink-web/e2e/reader-startup.mjs", &[], &["reader-startup"]),
        ("apps/vink-web/e2e/review-withdrawn-smoke.mjs", &[S::Review], &[]),
        ("apps/vink-web/e2e/submitted-revision-smoke.mjs", &[S::Review], &[]),
        ("apps/vink-web/e2e/visual-evidence.mjs",
            &[S::Reader, S::Discussion, S::Appearance, S::Desk, S::Editor, S::EditorChrome, S::EditorFormat],
            &[]),
        ("apps/vink-web/e2e/web-perf-baseline.mjs", &[S::PerfBaseline], &[]),
        ("apps/vink-web/e2e/hydrate-split-smoke.mjs", &[S::PerfBaseline], &[]),
        ("apps/vink-web/e2e/web-request-ledger.mjs", &[S::Reader], &[]),
        ("apps/vink-web/e2e/web-split-performance.mjs", &[S::Standalone, S::Collections], &[]),
        ("apps/vink-web/e2e/work-views-smoke.mjs", &[S::Reader, S::Standalone], &[]),
    ]
};
pub const BROWSER_DISPATCHER: &str = "apps/vink-web/e2e/browser-smoke.mjs";
/// Node tests and the static selector that runs them (`None`: no xtask selector).
pub const NODE_TESTS: [(&str, Option<&str>); 9] = [
    (
        "apps/vink-web/e2e/visual-evidence.test.mjs",
        Some("verify static visual"),
    ),
    (
        "apps/vink-web/e2e/web-perf-baseline.test.mjs",
        Some("verify static perf"),
    ),
    ("apps/vink-web/e2e/appearance-bootstrap.test.mjs", None),
    ("apps/vink-web/e2e/service-worker.test.mjs", None),
    ("apps/vink-web/assets/empty/verify.test.mjs", None),
    (IMAGE_PREPARER_TEST, None),
    (
        "packages/expressions/validate.test.mjs",
        Some("verify static assets"),
    ),
    (
        "apps/vink-preview/leptos/e2e/focus-capture.test.mjs",
        Some("verify preview"),
    ),
    (
        "apps/vink-preview/leptos/e2e/overlay-capture.test.mjs",
        Some("verify preview"),
    ),
];
/// SQL fixtures that `web.rs` loads for specific scenarios.
const WEB_SQL_FIXTURES: [(&str, &[Scenario]); 5] = [
    (
        "apps/vink-web/e2e/fixtures/sketches.sql",
        &[
            Scenario::Sketches,
            Scenario::Standalone,
            Scenario::Password,
            Scenario::GoogleSignIn,
        ],
    ),
    (
        "apps/vink-web/e2e/fixtures/discovery-publications.sql",
        &[
            Scenario::Discovery,
            Scenario::TaxonomyPlayground,
            Scenario::PerfBaseline,
            Scenario::ReturnPosition,
        ],
    ),
    (
        "apps/vink-web/e2e/fixtures/reputation.sql",
        &[Scenario::Reputation],
    ),
    (
        "apps/vink-web/e2e/fixtures/reader-contextual-auth.sql",
        &[Scenario::Auth],
    ),
    (
        "apps/vink-web/e2e/fixtures/web-perf-journey.sql",
        &[Scenario::PerfBaseline, Scenario::ReturnPosition],
    ),
];
/// Editor runtime consumers outside the Editor's own journeys: the #264 Markdown review editor,
/// publication after autosave and the CSR editor.
const EDITOR_CONSUMERS: [Scenario; 3] = [
    Scenario::Review,
    Scenario::Publication,
    Scenario::Standalone,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Pure parsing/planning/doctor code: the owner's tests are the boundary.
    Unit,
    Api,
    Docs,
    Repo,
    Tokens,
    Discussion,
    Expressions,
    Kani,
    Web,
    /// Hosts the release performance lab as well as the default Web scenarios.
    WebPerf,
    Admin,
    Preview,
    Cmp,
    Postgres,
    Infra,
    /// Runner code shared by every lane: any lane could observe the change.
    Shared,
}

/// Every xtask module and the lanes whose behavior it implements.
#[rustfmt::skip]
pub const XTASK_MODULES: &[(&str, &[Role])] = {
    use Role as R;
    &[
        ("api_reference", &[R::Docs, R::Api]),
        ("api_verify", &[R::Unit, R::Api]),
        ("build", &[R::WebPerf, R::Preview]),
        ("changed", &[R::Unit]),
        ("checks", &[R::Repo, R::Docs]),
        ("cli", &[R::Unit]),
        ("decision", &[R::Docs]),
        ("discussion", &[R::Discussion]),
        ("doctor", &[R::Unit]),
        ("env", &[R::Shared]),
        ("expressions", &[R::Expressions]),
        ("identity", &[R::Postgres]),
        ("infra", &[R::Infra]),
        ("kani", &[R::Kani]),
        ("legacy", &[R::Shared]),
        ("lifecycle", &[R::Shared]),
        ("main", &[R::Shared]),
        ("notifications", &[R::Postgres]),
        ("pgurl", &[R::Postgres, R::Web]),
        ("plan", &[R::Unit]),
        ("process", &[R::Shared]),
        ("protobuf", &[R::Api]),
        ("provision", &[R::Postgres]),
        ("admin", &[R::Admin]),
        ("tailwind", &[R::Web, R::Preview, R::Admin]),
        ("tailwind_inputs.mjs", &[R::Web]),
        ("ui_navigation", &[R::Preview]),
        ("ui_preview", &[R::Preview, R::Cmp]),
        ("ui_qualification", &[R::Preview, R::Cmp]),
        ("ui_states", &[R::Preview]),
        ("ui_toggle", &[R::Preview]),
        ("ui_tokens", &[R::Tokens, R::Cmp]),
        ("verify", &[R::Shared]),
        ("web", &[R::WebPerf]),
        ("web_assets", &[R::Web]),
        ("web_boundary", &[R::Web]),
        ("web_dag", &[R::Web]),
        ("web_split", &[R::Web, R::Infra]),
        ("web_split_budget", &[R::Web, R::Infra]),
        ("workflow", &[R::Shared]),
    ]
};

/// Directory prefixes of the production modules each `verify discussion` replay filter selects.
pub fn discussion_sources() -> Vec<String> {
    let mut out: Vec<String> = crate::discussion::FILTERS
        .iter()
        .map(|filter| {
            let module: Vec<_> = filter
                .split("::")
                .filter(|p| !p.is_empty() && !p.ends_with("tests") && !p.ends_with("_replay"))
                .collect();
            format!("services/vink-app/src/{}", module.join("/"))
        })
        .collect();
    let web = crate::discussion::WEB_REPLAY_FILTER.trim_end_matches("::");
    out.push(format!("apps/vink-web/src/{web}"));
    out.sort();
    out.dedup();
    out
}

pub fn classify(sel: &mut Selection, g: &Graph, path: &str, includers: &[String]) {
    let admin_source = path
        .strip_prefix("apps/vink-admin-web/")
        .is_some_and(|name| !matches!(name, "AGENTS.md" | "CLAUDE.md" | "GEMINI.md"));
    if admin_source || path.starts_with("xtask/fixtures/admin-host/") {
        sel.owner(path, "Vink Admin");
        if admin_source {
            sel.add("verify unit admin", "Staff route builders and state", path);
        }
        sel.add("verify admin", "Vink Admin package", path);
        sel.add("verify static repo", "resolved WASM dependency guard", path);
        sel.scenario(
            Scenario::Publication,
            "real Staff and Product sessions",
            path,
        );
        // Thống kê (#1030): its page and client, the stylesheet it shares (a day table that
        // scrolls sideways at 200% text only shows there) and its entry card on Hệ thống.
        if admin_source
            && (path.contains("analytics")
                || path == "apps/vink-admin-web/style/admin.css"
                || path == "apps/vink-admin-web/src/system/status_page.rs")
        {
            sel.scenario(
                Scenario::AdminAnalytics,
                "Thống kê against real rollups and both serving settings",
                path,
            );
        }
        return;
    }
    if WORKSPACE_FILES.contains(&path) || path.starts_with(".cargo/") {
        sel.owner(path, "workspace");
        sel.fallback(
            "workspace-wide build, toolchain, lock or Git input changes every owner",
            path,
        );
        return;
    }
    if matches!(path, ".ignore" | ".geminiignore" | ".claude/settings.json") {
        sel.owner(path, "agent search scope");
        sel.add("verify static repo", "agent search and edit rules", path);
        return;
    }
    if TWO_FACTOR_SOURCES.iter().any(|s| path.starts_with(s)) {
        sel.manual(
            TWO_FACTOR_LIVE,
            "second factor across the real App and Identity processes",
            path,
        );
    }
    let mut claimed = false;
    if crate::checks::retired_documentation_root(path) {
        sel.owner(path, "docs");
        sel.add(
            "verify static repo",
            "retired documentation root: verify single docs owner",
            path,
        );
        return;
    }
    if is_docs(path) {
        claimed = true;
        sel.owner(path, "docs");
        sel.add(
            "verify static docs",
            "docs/skills/decisions: skill metadata, decision registry and relative links",
            path,
        );
    }
    if path.starts_with("docs/api/") {
        claimed = true;
        sel.owner(path, "api docs");
        sel.add(
            "verify static api",
            "docs/api: API reference, catalog/fixture parity and App router mounts",
            path,
        );
    }
    if path.starts_with(".github/") {
        claimed = true;
        sel.owner(path, "ci");
        sel.add(
            "verify static repo",
            "CI definition: repository guards that read tool pins",
            path,
        );
        sel.manual(
            "GitHub Actions run for the changed workflow",
            "local lanes never execute CI definitions (GITHUB_CI evidence is separate)",
            path,
        );
    }
    claimed |= formal(sel, g, path);
    claimed |= tokens(sel, path);
    claimed |= stylesheet(sel, g, path);
    claimed |= web_assets(sel, path);
    claimed |= browser(sel, g, path);
    claimed |= contracts(sel, path);
    let migration = sql(sel, path);
    claimed |= migration;
    claimed |= cargo(sel, g, path);
    claimed |= other(sel, path);
    for includer in includers {
        claimed = true;
        let reason = format!("compile input of {includer} (include_*/module/migrate!)");
        if includer.starts_with("xtask/") || migration {
            // Data embedded by the harness, or migrations whose lanes the SQL rule owns:
            // rebuild and test the embedding package without its source-area lanes.
            let package = g.package_of(includer);
            if let Some(package) = package {
                sel.owner(path, &format!("{} (compile input)", package.label()));
            }
            direct(sel, package, path, &reason);
        } else {
            rust_input(sel, g, includer, path, &reason);
        }
    }
    if !claimed {
        sel.owner(path, "unknown");
        sel.unknown.insert(path.into());
        sel.fallback("no owner rule claims this input", path);
    }
}

/// Markdown anywhere is checked for links; fixture Markdown is test data, not docs.
fn is_docs(path: &str) -> bool {
    DOC_DIRS.iter().any(|d| path.starts_with(d))
        || (path.ends_with(".md") && !path.contains("/fixtures/"))
        || path == ".env.example"
}

fn formal(sel: &mut Selection, g: &Graph, path: &str) -> bool {
    let mut hit = false;
    for (dir, lane, what) in [
        (
            "services/vink-app/behavior/",
            "verify discussion",
            "Quint discussion/publication/target models, vectors and Rust replay",
        ),
        (
            "apps/vink-web/behavior/",
            "verify discussion",
            "Web read-lifecycle model and ReadOwner/PageChain replay",
        ),
        (
            "packages/expressions/behavior/",
            "verify expressions",
            "expression lifecycle model, trace drift and replay",
        ),
    ] {
        if path.starts_with(dir) {
            hit = true;
            sel.owner(path, "formal model");
            sel.add(lane, &format!("formal: {what}"), path);
        }
    }
    // Mobile `:core` replays the lifecycle part of the same vectors in place (#1057).
    if path.starts_with("apps/vink-web/behavior/read-lifecycle-") && path.ends_with(".json") {
        sel.add(
            "ui-preview cmp verify",
            "formal: mobile :core replays the Web read-lifecycle vectors",
            path,
        );
    }
    if discussion_sources().iter().any(|p| path.starts_with(p)) {
        sel.add(
            "verify discussion",
            "formal: production seam replayed by the discussion lane",
            path,
        );
    }
    if path.starts_with("packages/expressions/src/") {
        sel.add(
            "verify expressions",
            "formal: shared expression policy replay",
            path,
        );
    }
    if g.kani_inputs.iter().any(|p| path.starts_with(p.as_str())) {
        hit |= path.contains("/kani/");
        sel.add(
            "verify kani",
            "formal: compiled by an owner-local Kani manifest (all harnesses must verify)",
            path,
        );
    }
    hit
}

fn tokens(sel: &mut Selection, path: &str) -> bool {
    let outputs = crate::web_dag::TOKENS_SPEC.outputs;
    let input = path.starts_with(SHARED_UI_DIR);
    if !input && !outputs.contains(&path) {
        return false;
    }
    sel.owner(path, "ui tokens");
    sel.add(
        "verify static tokens",
        "generated UI tokens: source valid and CSS/Rust/Kotlin outputs match",
        path,
    );
    if input {
        let why = "shared UI source regenerates Web/Preview CSS, vink-ui Rust and CMP Kotlin";
        sel.artifact("generated UI token outputs", why, path);
        sel.web_all(why, path);
        sel.add("verify preview", why, path);
        sel.add("ui-preview cmp verify", why, path);
        sel.manual(
            "Android/iOS diagnostic hosts (opt-in, VINK_UI_NATIVE_TARGETS / ui-preview android|ios)",
            why,
            path,
        );
    } else if path.ends_with(".kt") {
        sel.add(
            "ui-preview cmp verify",
            "generated Kotlin feeds Compose Multiplatform",
            path,
        );
    }
    true
}

fn stylesheet(sel: &mut Selection, g: &Graph, path: &str) -> bool {
    let mut hit = false;
    for sheet in &g.stylesheets {
        if sheet.entry == crate::tailwind::ADMIN_ENTRY {
            if sheet.files.contains(path)
                || path.starts_with(crate::tailwind::DIR) && path.contains("/package")
            {
                hit = true;
                sel.add("verify admin", "Staff Tailwind input", path);
                sel.add("verify static repo", "Staff Tailwind source roots", path);
            }
            continue;
        }
        let web = sheet.entry == crate::tailwind::WEB_ENTRY;
        let artifact = if web {
            "Web stylesheet /pkg/vink.css (Tailwind)"
        } else {
            "Preview stylesheet vink-preview.css (Tailwind)"
        };
        let imported = sheet.files.contains(path);
        let package = path.starts_with(crate::tailwind::DIR)
            && path
                .rsplit('/')
                .next()
                .is_some_and(|name| name.starts_with("package"));
        if imported || package {
            hit = true;
            sel.owner(path, "stylesheet");
            let why = format!("CSS import closure of {}", sheet.entry);
            sel.artifact(artifact, &why, path);
            sel.add(
                "verify static repo",
                "Tailwind input guard and package boundaries",
                path,
            );
            sel.add(
                "verify static tokens",
                "stylesheet build runs the token check first",
                path,
            );
            if web {
                sel.web_all(&format!("{why}: global to every SSR/CSR route"), path);
                sel.manual(
                    "open same-scenario captures at the affected themes, sizes and text scales",
                    "CSS changes need inspected visual evidence, not only DOM checks",
                    path,
                );
            } else {
                sel.add("verify preview", &why, path);
            }
        } else if sheet.sources.iter().any(|s| path.starts_with(s.as_str())) {
            sel.artifact(
                artifact,
                &format!("Tailwind scans class names in {}", sheet.entry),
                path,
            );
        }
    }
    hit
}

fn web_assets(sel: &mut Selection, path: &str) -> bool {
    if path.starts_with(EDITOR_DIR) {
        let why = "Editor runtime: typecheck, Markdown and image checks and bundles run in every Web build";
        sel.owner(path, "editor");
        sel.artifact(
            "Editor runtime /pkg/vink-editor.js and vink-image-worker.js",
            why,
            path,
        );
        if path.starts_with(IMAGE_PREPARER_DIR) {
            node_test(sel, IMAGE_PREPARER_TEST, None, path);
        }
        sel.add(
            "verify static repo",
            "Editor packages are pinned and locked",
            path,
        );
        sel.scenario(Scenario::Editor, why, path);
        sel.scenarios(EDITOR_AREA, why, path);
        sel.later(&EDITOR_CONSUMERS, why, path);
        return true;
    }
    if path.starts_with(&format!("{}/", crate::checks::FONTS_DIR))
        || path.starts_with(&format!("{}/", crate::checks::BRAND_DIR))
    {
        let why = "static Web asset (#500 receipt: file set and SHA-256 must match)";
        sel.owner(path, "web assets");
        sel.artifact("Web static fonts/brand", why, path);
        sel.add(
            "verify static repo",
            "font and brand provenance guards",
            path,
        );
        sel.web_all(why, path);
        return true;
    }
    if path.starts_with("apps/vink-web/assets/avatars/") || path == crate::build::AVATAR_MANIFEST {
        let why = "avatar catalogue pins runtime derivatives and App's allowlist";
        sel.owner(path, "web assets");
        sel.artifact("Web preset avatar WebP", why, path);
        sel.add("verify static assets", why, path);
        sel.web_all(why, path);
        return true;
    }
    if path == crate::build::SERVICE_WORKER {
        let why = "Product Service Worker copied to the site root (#940)";
        sel.owner(path, "web assets");
        node_test(sel, "apps/vink-web/e2e/service-worker.test.mjs", None, path);
        sel.scenario(Scenario::Notifications, why, path);
        sel.add("verify unit xtask", "runtime script admission", path);
        return true;
    }
    if path.starts_with(EMPTY_ARTWORK_DIR) {
        let why = "empty artwork derivatives copied into /pkg";
        sel.owner(path, "web assets");
        sel.artifact("Web empty artwork", why, path);
        sel.add(
            "verify static assets",
            "WebP container, dimensions, hash and byte budget",
            path,
        );
        sel.web_all(why, path);
        return true;
    }
    if matches!(
        path,
        EDGE_WORKER | EDGE_WORKER_TEST | CANONICAL_URL_FIXTURES
    ) {
        sel.owner(path, "canonical URL edge");
        node_test(sel, EDGE_WORKER_TEST, None, path);
        if path != EDGE_WORKER_TEST {
            sel.scenario(
                Scenario::Standalone,
                "dev-server.mjs serves canonical redirects through the Worker's handlers",
                path,
            );
        }
        if path == CANONICAL_URL_FIXTURES {
            sel.scenario(
                Scenario::Appearance,
                "canonical-urls-smoke.mjs reads the fixture for the SSR redirects",
                path,
            );
            sel.add(
                "ui-preview cmp verify",
                "mobile :core reads canonical-urls-fixtures.json in place",
                path,
            );
        }
        return true;
    }
    if matches!(
        path,
        "apps/vink-web/index.html"
            | "apps/vink-web/dev-server.mjs"
            | "infra/cloudflare/production/local-edge.mjs"
    ) {
        sel.owner(path, "standalone shell");
        sel.scenario(
            Scenario::Standalone,
            "CSR index, local edge or dev server used by the standalone fixture",
            path,
        );
        return true;
    }
    false
}

fn browser(sel: &mut Selection, g: &Graph, path: &str) -> bool {
    if path == IMAGE_PREPARER_BURST {
        sel.owner(path, "editor images");
        sel.manual(
            "rerun the typing-during-burst measurement as apps/vink-web/editor/README.md describes",
            "reproducible measurement script; no lane executes it",
            path,
        );
        return true;
    }
    if path == IMAGE_SAFARI {
        sel.owner(path, "editor images");
        sel.manual(
            "rerun the Safari journey as apps/vink-web/editor/README.md describes",
            "needs a booted iOS simulator; no lane executes it",
            path,
        );
        return true;
    }
    if path == BROWSER_DISPATCHER {
        let why = "browser dispatcher hosts every phase and inline assertion";
        manual_phases(sel, &["reader-bundle"], path);
        sel.owner(path, "browser fixture");
        sel.web_all(why, path);
        sel.later(&RELEASE, why, path);
        return true;
    }
    if let Some((_, selector)) = NODE_TESTS.iter().find(|(t, _)| *t == path) {
        sel.owner(path, "node test");
        node_test(sel, path, *selector, path);
        return true;
    }
    if let Some((_, scenarios)) = WEB_SQL_FIXTURES.iter().find(|(f, _)| *f == path) {
        sel.owner(path, "browser fixture");
        sel.scenarios(
            scenarios,
            "SQL fixture loaded by web.rs for this scenario",
            path,
        );
        return true;
    }
    if !super::graph::BROWSER_DIRS
        .iter()
        .any(|d| path.starts_with(d))
    {
        return false;
    }
    sel.owner(path, "browser fixture");
    let mut roots = vec![path.to_string()];
    roots.extend(g.importer_closure(path));
    // A Preview runner, or a shared helper (such as the UI library's Select probe) it imports.
    let preview = roots.iter().any(|root| root.starts_with(PREVIEW_DIR));
    if preview {
        sel.add(
            "verify preview",
            "Preview browser fixture, capture oracle or a helper its runner imports",
            path,
        );
    }
    let mut mapped = false;
    let mut own: &[Scenario] = &[];
    let mut calls = Vec::new();
    for root in &roots {
        let via = if root == path {
            "browser fixture called by this scenario".to_string()
        } else {
            format!("imported (transitively) by {root}")
        };
        if root == BROWSER_DISPATCHER {
            // Reaching the dispatcher through a registered module is mapped by that module.
            let direct = g
                .importers
                .get(path)
                .is_some_and(|i| i.contains(BROWSER_DISPATCHER));
            if direct && !BROWSER_MODULES.iter().any(|(m, _, _)| *m == path) {
                sel.fallback(
                    "browser module imported by the dispatcher is missing from BROWSER_MODULES",
                    path,
                );
                mapped = true;
            }
        } else if let Some((_, scenarios, phases)) =
            BROWSER_MODULES.iter().find(|(m, _, _)| m == root)
        {
            if root == path {
                own = scenarios;
            }
            calls.push((scenarios.to_vec(), via));
            manual_phases(sel, phases, path);
            mapped = true;
        } else if let Some((_, selector)) = NODE_TESTS.iter().find(|(t, _)| t == root) {
            node_test(sel, root, *selector, path);
            mapped = true;
        }
    }
    sel.module(own, &calls, path);
    if !mapped && !preview {
        sel.fallback("browser module with no registered caller", path);
    }
    true
}

fn manual_phases(sel: &mut Selection, phases: &[&str], path: &str) {
    for phase in phases {
        sel.manual(
            &format!("browser phase `{phase}`: no xtask scenario runs it (node apps/vink-web/e2e/browser-smoke.mjs --phase {phase} against a prepared App)"),
            "browser assertions or setup specific to this manual phase",
            path,
        );
    }
}

fn node_test(sel: &mut Selection, test: &str, selector: Option<&str>, path: &str) {
    match selector {
        Some(cmd) => sel.add(cmd, &format!("Node test {test}"), path),
        None => sel.manual(
            &format!("node --test {test} (no xtask selector runs it)"),
            "Node test outside every xtask lane",
            path,
        ),
    }
}

fn contracts(sel: &mut Selection, path: &str) -> bool {
    if path == "services/vink-app/contracts/http/v1/catalog.toml" {
        sel.owner(path, "app HTTP catalog");
        sel.add(
            "verify static api",
            "generated API pages, fixtures and mounted routes",
            path,
        );
        return true;
    }
    // Defensive match retained for top-level `contracts/**` contract-spec changes (AC-05).
    if path.starts_with("contracts/") {
        sel.owner(path, "api contract");
        sel.add(
            "verify static api",
            "contract: API catalog, fixture and router parity",
            path,
        );
        sel.add(
            "verify api contract",
            "contract: provider and consumer fixture/shape tests",
            path,
        );
        return true;
    }
    let (owner, checks): (&str, &[&str]) = if path.starts_with("services/vink-app/contracts/") {
        (
            "app HTTP contract",
            &[
                "verify static api",
                "verify api contract",
                "verify unit app",
                "verify postgres app",
                "verify unit web",
                "verify unit notifications",
            ],
        )
    } else if path.starts_with("services/vink-identity/contracts/") {
        (
            "identity RPC contract",
            &[
                "verify api contract --domain auth",
                "verify unit identity",
                "verify postgres identity",
                "verify unit app",
            ],
        )
    } else if path.starts_with("services/vink-notifications/contracts/") {
        (
            "notifications RPC contract",
            &[
                "verify api contract --domain notifications",
                "verify unit notifications",
                "verify postgres",
                "verify unit app",
            ],
        )
    } else {
        return false;
    };
    sel.owner(path, owner);
    for cmd in checks {
        sel.add(
            cmd,
            "contract: producer and consumer fixture/shape tests",
            path,
        );
    }
    if owner.starts_with("identity") {
        sel.identity_web("Identity contract consumed across real processes", path);
    } else {
        sel.consumer(
            "verify web --scenario <consumers>",
            "browser consumers of a contract: add the routes' scenarios when the response shape or status changes",
            path,
        );
    }
    true
}

fn sql(sel: &mut Selection, path: &str) -> bool {
    if path.starts_with("services/postgres/") {
        sel.owner(path, "PostgreSQL provisioning");
        sel.add(
            "verify postgres",
            "provisioning, roles and recovery affect every database owner",
            path,
        );
        return true;
    }
    if path.starts_with("packages/store-postgres/tests/migrations/") {
        sel.owner(path, "store test migrations");
        sel.add(
            "verify postgres store",
            "shared migrator fixtures on a real cluster",
            path,
        );
        return true;
    }
    for (dir, owner) in [
        ("services/vink-app/", "app"),
        ("services/vink-identity/", "identity"),
        ("services/vink-notifications/", "notifications"),
    ] {
        let Some(local) = path.strip_prefix(dir) else {
            continue;
        };
        if !(local.starts_with("migrations/") || local.starts_with("migrations-rollback/")) {
            continue;
        }
        sel.owner(path, &format!("{owner} migrations"));
        sel.add(
            &format!("verify postgres {owner}"),
            "migration: owner persistence tests on a real cluster",
            path,
        );
        sel.add(
            "verify postgres lifecycle",
            "migration: chain, role fences, provisioning, backup/restore and rollback",
            path,
        );
        if owner == "app" {
            sel.consumer(
                "verify web",
                "Web scenarios use App migrations only through vink-app persistence (selected when that source changes)",
                path,
            );
        }
        return true;
    }
    false
}

fn other(sel: &mut Selection, path: &str) -> bool {
    if path.starts_with(BENCH_DIR) {
        sel.owner(path, "app benchmarks");
        sel.manual(
            "rerun the changed benchmark on a scratch PostgreSQL/host as its README describes",
            "reproducible measurement scripts; no lane executes them",
            path,
        );
        return true;
    }
    if path == IMAGE_CORPUS_GENERATOR {
        sel.owner(path, "media test corpus");
        sel.manual(
            "regenerate services/vink-media/fixtures/image-corpus.txt, then run verify unit media",
            "corpus generator; no lane executes it",
            path,
        );
        return true;
    }
    if path.starts_with(MOBILE_DIR) {
        sel.owner(path, "mobile");
        sel.add(
            "ui-preview cmp verify",
            "mobile :core/:shared tests and resolved dependency graph",
            path,
        );
        sel.add(
            "verify static repo",
            "mobile source boundaries (checks::mobile)",
            path,
        );
        sel.manual(
            "iOS compile/test of :core/:shared on macOS, Android compile with an SDK (VINK_UI_NATIVE_TARGETS=1)",
            "native targets are outside the default lanes",
            path,
        );
        return true;
    }
    if CMP_DIRS.iter().any(|d| path.starts_with(d)) {
        sel.owner(path, "cmp");
        sel.add(
            "ui-preview cmp verify",
            "Compose Multiplatform UI and desktop preview",
            path,
        );
        sel.manual(
            "Android/iOS diagnostic hosts (opt-in, ui-preview android|ios)",
            "native targets are outside the default lanes",
            path,
        );
        return true;
    }
    if path.starts_with(PREVIEW_DIR) && !path.ends_with(".rs") {
        sel.owner(path, "preview");
        sel.add(
            "verify preview",
            "Leptos preview assets and browser checks",
            path,
        );
        return true;
    }
    if path.starts_with("packages/expressions/")
        && !path.ends_with(".rs")
        && !path.starts_with("packages/expressions/behavior/")
        && !path.starts_with("packages/expressions/kani/")
    {
        sel.owner(path, "expressions assets");
        sel.add(
            "verify static assets",
            "expression manifest, Unicode, hash and drift",
            path,
        );
        sel.add("verify expressions", "expression catalog and model", path);
        sel.add("verify preview", "expression renderer in Preview", path);
        return true;
    }
    // Markdown under infra/ is documentation only (claimed by the docs rule).
    if (path.starts_with("infra/") && !path.ends_with(".md")) || path == ".dockerignore" {
        sel.owner(path, "infra");
        sel.add(
            "verify unit xtask",
            "infra inventory and DNS plan tests live in xtask",
            path,
        );
        sel.manual(
            "operator/OCI verification of infra assets (infra/production/README.md)",
            "deployment assets are not executed by local lanes",
            path,
        );
        return true;
    }
    if path.starts_with("tools/") {
        sel.owner(path, "local budget");
        sel.manual(
            "python3.13 tools/test_local_budget.py (no xtask selector)",
            "local resource launcher and its tests",
            path,
        );
        return true;
    }
    false
}

fn cargo(sel: &mut Selection, g: &Graph, path: &str) -> bool {
    let Some(package) = g.package_of(path) else {
        return false;
    };
    let local = &path[package.dir.len()..];
    let label = package.label();
    if local == "Cargo.toml" || local == "build.rs" {
        sel.owner(path, &label);
        let why = "manifest/build script: dependencies, features and targets of this package";
        // The manifest affects the whole package: its composition root stands for every area.
        let root = if package.owner == Some(UnitOwner::Xtask) {
            "src/main.rs"
        } else {
            "src/lib.rs"
        };
        rust_source(sel, g, package, root, path, why);
        sel.manual(
            "confirm Cargo.lock is unchanged or review the lock diff (selected separately when it changes)",
            why,
            path,
        );
        return true;
    }
    if local.starts_with("src/") {
        sel.owner(path, &label);
        rust_source(sel, g, package, local, path, "source of this package");
        return true;
    }
    if let Some(rest) = local.strip_prefix("tests/") {
        sel.owner(path, &label);
        direct_compile(sel, package, path, "test source of this package");
        let module_dir = rest.split_once('/').map(|(dir, _)| dir);
        let targets: Vec<_> = package
            .tests()
            .filter(|t| {
                t.src == path
                    || module_dir.is_some_and(|d| t.src.ends_with(&format!("tests/{d}.rs")))
            })
            .collect();
        let targets = if targets.is_empty() {
            package.tests().collect() // shared support or fixtures: every test target
        } else {
            targets
        };
        for target in targets {
            test_target(sel, package, &target.name, path);
        }
        return true;
    }
    if local.starts_with("examples/") || local.starts_with("benches/") {
        sel.owner(path, &label);
        direct_compile(sel, package, path, "example/bench target of this package");
        return true;
    }
    false
}

/// A source file of `includer` changed (or one of its compile inputs did).
fn rust_input(sel: &mut Selection, g: &Graph, includer: &str, path: &str, reason: &str) {
    let Some(package) = g.package_of(includer) else {
        sel.fallback("compile input of a file outside the workspace", path);
        return;
    };
    sel.owner(path, &format!("{} (compile input)", package.label()));
    let local = &includer[package.dir.len()..];
    if let Some(rest) = local.strip_prefix("tests/") {
        direct_compile(sel, package, path, reason);
        let stem = rest.split('/').next().unwrap_or("").trim_end_matches(".rs");
        for target in package.tests().filter(|t| t.name == stem) {
            test_target(sel, package, &target.name, path);
        }
    } else {
        rust_source(sel, g, package, local, path, reason);
    }
}

fn rust_source(
    sel: &mut Selection,
    g: &Graph,
    package: &Package,
    local: &str,
    path: &str,
    why: &str,
) {
    direct(sel, Some(package), path, why);
    package_lanes(sel, package, local, path);
    for consumer in g.dependents(&package.name) {
        let reason = format!(
            "dependency closure: {} depends on {}",
            consumer.name, package.name
        );
        direct(sel, Some(consumer), path, &reason);
        boundary(sel, consumer, path, &reason);
    }
}

fn owner_or_fallback(sel: &mut Selection, package: &Package, path: &str) -> Option<&'static str> {
    match package.owner {
        Some(owner) => Some(owner.name()),
        None => {
            sel.fallback(
                "workspace package has no xtask owner selector (extend UnitOwner)",
                path,
            );
            None
        }
    }
}

fn direct_compile(sel: &mut Selection, package: &Package, path: &str, why: &str) {
    let Some(owner) = owner_or_fallback(sel, package, path) else {
        return;
    };
    sel.add(
        &format!("verify check {owner} --target all-targets"),
        &format!("{why}: compile every target"),
        path,
    );
}

/// Compile all targets and feature variants, run lib/bins unit tests and classify integration
/// targets. PostgreSQL gets a dedicated selector from the rules for each affected area.
fn direct(sel: &mut Selection, package: Option<&Package>, path: &str, why: &str) {
    let Some(package) = package else {
        sel.fallback("xtask package missing from cargo metadata", path);
        return;
    };
    direct_compile(sel, package, path, why);
    let Some(owner) = package.owner else {
        return;
    };
    for variant in ["api", "ssr", "hydrate", "csr"] {
        if CheckTarget::parse(owner, variant).is_ok() && declares(package, variant) {
            sel.add(
                &format!("verify check {} --target {variant}", owner.name()),
                &format!("{why}: feature/target variant `{variant}`"),
                path,
            );
        }
    }
    if package
        .targets
        .iter()
        .any(|t| matches!(t.kind.as_str(), "lib" | "bin" | "cdylib" | "rlib"))
    {
        sel.add(
            &format!("verify unit {}", owner.name()),
            &format!("{why}: lib/bins unit and contract tests"),
            path,
        );
    }
    for target in package.tests().filter(|t| t.name != "postgres") {
        test_target(sel, package, &target.name, path);
    }
}

/// A compile variant exists only when Cargo declares the feature it selects.
pub fn declares(package: &Package, variant: &str) -> bool {
    let feature = match variant {
        "api" => "default",
        "ssr" if package.features.contains("legacy-ssr") => "legacy-ssr",
        other => other,
    };
    package.features.contains(feature)
}

fn test_target(sel: &mut Selection, package: &Package, name: &str, path: &str) {
    let Some(owner) = package.owner else {
        return;
    };
    match (owner, name) {
        (_, "postgres") => sel.add(
            &format!("verify postgres {}", owner.name()),
            "integration target `postgres` on a real cluster",
            path,
        ),
        (UnitOwner::App, "proto_baseline") => sel.manual(
            "cargo test --locked --release -p vink-app --test proto_baseline -- --ignored --nocapture",
            "opt-in release benchmark; all cases are ignored in the default test lane",
            path,
        ),
        _ => sel.add(
            &format!("verify unit {} --test {name}", owner.name()),
            &format!("integration target `{name}` of {}", package.name),
            path,
        ),
    }
}

/// Lanes for a direct change to `package`, refined by source area where one exists.
fn package_lanes(sel: &mut Selection, package: &Package, local: &str, path: &str) {
    use UnitOwner as U;
    let Some(owner) = package.owner else { return };
    match owner {
        U::App if package.name == "vink-worker" => {
            sel.add(
                "verify postgres",
                "worker/relay processes across App, Notifications and recovery",
                path,
            );
            if local == "src/taxonomy_worker.rs" {
                sel.scenario(
                    Scenario::TaxonomyPlayground,
                    "taxonomy shadow worker exercised by the Playground scenario",
                    path,
                );
            }
        }
        U::App => app_lanes(sel, local, path),
        U::Web => {
            sel.web_all("Web crate renders every SSR/hydrated/CSR route", path);
            let module = local.strip_prefix("src/").unwrap_or(local);
            for (prefix, scenarios) in WEB_AREAS {
                if module.starts_with(prefix) {
                    sel.scenarios(scenarios, "Web area of this journey", path);
                }
            }
        }
        U::Identity => {
            sel.add(
                "verify postgres identity",
                "Identity service persistence and readiness",
                path,
            );
            sel.identity_web("real Identity process behind the auth scenarios", path);
        }
        U::Notifications => {
            sel.add(
                "verify postgres",
                "service plus App Gateway/worker relay across processes, roles and recovery",
                path,
            );
            sel.add("verify unit app", "App Gateway and relay consumers", path);
        }
        U::Store => {
            sel.add(
                "verify postgres",
                "shared pool/migrator used by every database owner and the lifecycle",
                path,
            );
            sel.web_all(
                "xtask Web verification creates its scratch databases with the shared migrator",
                path,
            );
        }
        U::Expressions => {
            sel.add(
                "verify static assets",
                "expression catalog and manifest",
                path,
            );
        }
        U::Admin => {
            sel.add("verify admin", "Staff CSR package", path);
            sel.scenario(
                Scenario::Publication,
                "real Staff and Product sessions",
                path,
            );
        }
        U::WebAuth => {
            sel.add(
                "verify static repo",
                "headless auth dependency boundary",
                path,
            );
            sel.scenarios(&SIGN_IN, "headless auth policy of the sign-in forms", path);
        }
        U::Media => sel.add(
            "verify static repo",
            "media crate dependency and domain boundaries",
            path,
        ),
        U::ReadLifecycle => {
            sel.add(
                "verify static repo",
                "dependency-free read lifecycle boundary",
                path,
            );
            sel.add(
                "verify discussion",
                "formal: Web read-lifecycle replay drives this ReadOwner",
                path,
            );
        }
        U::Preview => {
            sel.add("verify preview", "Leptos preview browser checks", path);
            if local == "src/taxonomy_playground.rs" {
                sel.scenario(
                    Scenario::TaxonomyPlayground,
                    "Playground UI mounted by App at /taxonomy-playground/",
                    path,
                );
            }
        }
        U::HttpNegotiation => sel.add(
            "verify static repo",
            "dependency-free HTTP content negotiation boundary",
            path,
        ),
        U::UnixSocket => sel.add(
            "verify static repo",
            "dependency-free Unix socket binding boundary",
            path,
        ),
        U::Xtask => xtask_lanes(sel, local, path),
        U::Ui | U::Patterns | U::Intl | U::Markdown | U::WorkViews | U::PublicUrl => {}
    }
}

fn app_lanes(sel: &mut Selection, local: &str, path: &str) {
    let pg = "verify postgres app";
    if local.starts_with("src/domain/") || local == "src/domain.rs" {
        sel.consumer(
            pg,
            "pure domain: add it when the rule changes persisted or HTTP-visible behavior",
            path,
        );
        return;
    }
    match local {
        "src/lib.rs" | "src/main.rs" | "src/runtime.rs" | "src/config.rs" | "src/http/ssr.rs"
        | "src/http/mod.rs" => {
            sel.add(pg, "App composition, router or SSR serving", path);
            sel.add(
                "verify postgres lifecycle",
                "binaries, configuration rejection and provisioning",
                path,
            );
            sel.web_all("App serves every Web route", path);
        }
        "src/dev_seed.rs" => {
            sel.add(pg, "sample fixture seed", path);
            sel.web_all("Web scenarios start from the sample seed", path);
        }
        l if l.starts_with("src/notification_")
            || l.starts_with("src/bin/")
            || l.ends_with("_worker.rs") =>
        {
            sel.add(
                "verify postgres",
                "worker/relay processes across App, Notifications and recovery",
                path,
            );
        }
        l if l.starts_with("src/identity/") => {
            sel.add(pg, "App identity client", path);
            sel.identity_web("App talks to the real Identity process", path);
        }
        "src/http/taxonomy_playground.rs"
        | "src/application/taxonomy_provider.rs"
        | "src/persistence/taxonomy/jobs.rs" => {
            sel.add(
                pg,
                "taxonomy shadow API, provider or job store on a real cluster",
                path,
            );
            sel.scenario(
                Scenario::TaxonomyPlayground,
                "internal Playground API, provider or job store exercised by taxonomy-playground",
                path,
            );
        }
        "src/media.rs" => sel.add(pg, "image intake against a real store and cluster", path),
        l if l.starts_with("src/http/")
            || l.starts_with("src/application/")
            || l.starts_with("src/persistence/") =>
        {
            sel.add(pg, "HTTP/application/persistence on a real cluster", path);
            sel.consumer(
                "verify web --scenario <consumers>",
                "add the scenarios of affected routes when a Web-visible response changes",
                path,
            );
        }
        _ => {
            sel.add(pg, "unclassified App source area", path);
            sel.web_all("unclassified App source area", path);
        }
    }
}

fn xtask_lanes(sel: &mut Selection, local: &str, path: &str) {
    let stem = local
        .trim_start_matches("src/")
        .split('/')
        .next()
        .unwrap_or(local)
        .trim_end_matches(".rs");
    let Some((_, roles)) = XTASK_MODULES.iter().find(|(m, _)| *m == stem) else {
        sel.fallback("xtask module missing from XTASK_MODULES", path);
        return;
    };
    for role in *roles {
        let why = format!("xtask `{stem}` implements this lane");
        match role {
            Role::Unit => {}
            Role::Api => {
                sel.add("verify static api", &why, path);
                sel.add("verify api contract", &why, path);
            }
            Role::Docs => sel.add("verify static docs", &why, path),
            Role::Repo => sel.add("verify static repo", &why, path),
            Role::Tokens => sel.add("verify static tokens", &why, path),
            Role::Discussion => sel.add("verify discussion", &why, path),
            Role::Expressions => sel.add("verify expressions", &why, path),
            Role::Kani => sel.add("verify kani", &why, path),
            Role::Web => sel.web_all(&why, path),
            Role::WebPerf => {
                sel.web_all(&why, path);
                sel.later(&RELEASE, &why, path);
            }
            Role::Admin => {
                sel.add("verify admin", &why, path);
                sel.scenario(Scenario::Publication, &why, path);
            }
            Role::Preview => sel.add("verify preview", &why, path),
            Role::Cmp => sel.add("ui-preview cmp verify", &why, path),
            Role::Postgres => sel.add("verify postgres", &why, path),
            Role::Infra => sel.manual(
                "operator/OCI verification of infra assets (infra/production/README.md)",
                &why,
                path,
            ),
            Role::Shared => sel.fallback("shared xtask runner code", path),
        }
    }
}

/// Lanes owned by a package that only depends on the changed one.
fn boundary(sel: &mut Selection, consumer: &Package, path: &str, why: &str) {
    use UnitOwner as U;
    match consumer.owner {
        Some(U::App) => sel.add("verify postgres app", why, path),
        Some(U::Web) => sel.web_all(why, path),
        Some(U::Identity) => {
            sel.add("verify postgres identity", why, path);
            sel.identity_web(why, path);
        }
        Some(U::Notifications) | Some(U::Store) => sel.add("verify postgres", why, path),
        Some(U::Admin) => {
            sel.add("verify admin", why, path);
            sel.later(&[Scenario::Publication], why, path);
        }
        Some(U::Preview) => sel.add("verify preview", why, path),
        Some(U::Expressions) => sel.add("verify expressions", why, path),
        _ => {}
    }
}
