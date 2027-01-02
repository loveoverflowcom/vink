//! Headless API verification (`cargo xtask verify api`) and redacted local-outbox OTP helper
//! (`cargo xtask api-otp`). Never builds WASM/SSR bundles or launches Chrome.
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::env::{self, Env};
use crate::pgurl::PgUrl;
use crate::plan::{Artifact, Service, Tool, UnitOwner};
use crate::{
    TEST_DATABASE_URL, TEST_DATABASE_URL_MISSING, build, doctor, identity, lifecycle,
    notifications, process, provision, root, verify,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiDomain {
    All,
    Auth,
    Staff,
    Publication,
    Moderation,
    Reports,
    Discussion,
    Drafts,
    Endorsement,
    Discovery,
    Notifications,
    Collections,
    Social,
}

impl ApiDomain {
    pub const ALL: [Self; 13] = [
        Self::All,
        Self::Auth,
        Self::Staff,
        Self::Publication,
        Self::Moderation,
        Self::Reports,
        Self::Discussion,
        Self::Drafts,
        Self::Endorsement,
        Self::Discovery,
        Self::Notifications,
        Self::Collections,
        Self::Social,
    ];

    pub const CONCRETE: [Self; 12] = [
        Self::Auth,
        Self::Staff,
        Self::Publication,
        Self::Moderation,
        Self::Reports,
        Self::Discussion,
        Self::Drafts,
        Self::Endorsement,
        Self::Discovery,
        Self::Notifications,
        Self::Collections,
        Self::Social,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Auth => "auth",
            Self::Staff => "staff",
            Self::Publication => "publication",
            Self::Moderation => "moderation",
            Self::Reports => "reports",
            Self::Discussion => "discussion",
            Self::Drafts => "drafts",
            Self::Endorsement => "endorsement",
            Self::Discovery => "discovery",
            Self::Notifications => "notifications",
            Self::Collections => "collections",
            Self::Social => "social",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|domain| domain.name() == raw)
            .ok_or_else(|| {
                let names: Vec<_> = Self::ALL.into_iter().map(Self::name).collect();
                format!(
                    "unknown API domain `{raw}`; expected one of: {}",
                    names.join(", ")
                )
            })
    }

    /// Provider and consumer pure/contract unit test slices (no DB, no WASM, no Chrome).
    fn contract_slices(self) -> &'static [(UnitOwner, Option<&'static str>)] {
        use UnitOwner as U;
        match self {
            Self::All => &[
                (U::App, Some("http::staff_members::tests::")),
                (U::App, Some("http::contract::")),
                (U::App, Some("http::reports::tests::")),
                (U::App, Some("http::auth::tests::")),
                (U::App, Some("http::automation::tests::")),
                (U::App, Some("http::auth::google::tests::")),
                (U::App, Some("http::identity_tests::two_factor::")),
                (U::App, Some("http::auth::factors::")),
                (U::App, Some("http::identity_tests::google_")),
                (U::App, Some("http::auth::staff::tests::")),
                (U::App, Some("identity::client::")),
                (U::App, Some("http::feed::tests::")),
                (U::App, Some("http::saved_works::tests::")),
                (U::App, Some("notification_inbox::tests::")),
                (U::App, Some("notification_transport::tests::")),
                (U::Identity, Some("http::tests::")),
                (U::Notifications, None),
                (U::Web, Some("contract::")),
                (U::Web, Some("public_transport::tests::")),
                (U::Web, Some("notifications::")),
                (U::Admin, None),
            ],
            Self::Auth => &[
                (U::App, Some("http::identity_tests::two_factor::")),
                (U::App, Some("http::auth::factors::")),
                (U::App, Some("http::auth::tests::")),
                (U::App, Some("http::automation::tests::")),
                (U::App, Some("http::auth::google::tests::")),
                (U::App, Some("http::identity_tests::google_")),
                (U::App, Some("identity::client::")),
                (U::Identity, Some("http::tests::")),
                (U::Identity, Some("google::tests::")),
                (U::Web, Some("contract::tests::decodes_auth")),
                (U::Web, Some("contract::proto::tests::auth_bindings")),
            ],
            Self::Staff => &[
                (U::App, Some("http::identity_tests::two_factor::")),
                (U::App, Some("http::staff_members::tests::")),
                (U::App, Some("http::staff_analytics::tests::")),
                (U::App, Some("http::reports::tests::")),
                (U::App, Some("http::auth::staff::tests::")),
                (U::App, Some("http::catalog_tests::")),
                (U::Identity, Some("http::tests::session_purpose")),
                (U::Admin, None),
            ],
            Self::Publication => &[
                (U::App, Some("http::contract::tests::author_publication::")),
                (
                    U::App,
                    Some("http::contract::tests::public_responses_match_fixtures"),
                ),
                (U::Web, Some("contract::publication::")),
                (U::Web, Some("contract::author_works::")),
                (
                    U::Web,
                    Some("contract::tests::classifies_every_publication_refusal"),
                ),
            ],
            Self::Moderation => &[
                (U::App, Some("http::staff_members::tests::")),
                (
                    U::App,
                    Some(
                        "http::contract::tests::discussion::moderation_messages_and_errors_match_fixtures",
                    ),
                ),
                (U::App, Some("http::catalog_tests::")),
                (U::Web, Some("contract::moderation::")),
                (
                    U::Web,
                    Some("contract::tests::decodes_hidden_reader_and_appeal_without_staff_fields"),
                ),
            ],
            Self::Reports => &[
                (U::App, Some("http::reports::tests::")),
                (U::Web, Some("contract::reports::")),
                (U::Admin, Some("api::tests::reports_")),
            ],
            Self::Discussion => &[
                (U::App, Some("http::contract::tests::discussion::")),
                (U::Web, Some("contract::tests::decodes_discussion_fixtures")),
                (
                    U::Web,
                    Some("contract::tests::classifies_discussion_error_fixtures"),
                ),
            ],
            Self::Drafts => &[
                (
                    U::App,
                    Some("http::contract::tests::draft_messages_match_fixtures"),
                ),
                (
                    U::Web,
                    Some("contract::tests::classifies_every_error_fixture"),
                ),
            ],
            Self::Endorsement => &[
                (U::App, Some("http::contract::tests::endorsement::")),
                (
                    U::Web,
                    Some("contract::tests::decodes_endorsement_fixtures"),
                ),
                (
                    U::Web,
                    Some("contract::tests::classifies_endorsement_error_fixtures"),
                ),
            ],
            Self::Discovery => &[
                (U::App, Some("http::contract::tests::taxonomy::")),
                (
                    U::App,
                    Some("http::contract::tests::author_search_uses_the_public_reference_contract"),
                ),
                (U::Web, Some("contract::tests::decodes_tag_fixtures")),
                (
                    U::Web,
                    Some("contract::tests::classifies_tag_error_fixtures"),
                ),
            ],
            Self::Notifications => &[
                (
                    U::App,
                    Some("http::contract::tests::notifications_examples_match_fixture"),
                ),
                (U::App, Some("http::notifications::tests::")),
                (U::App, Some("http::contract::tests::web_push_contract::")),
                (U::App, Some("notification_inbox::tests::")),
                (U::App, Some("notification_transport::tests::")),
                (U::Web, Some("notifications::")),
                (U::Notifications, None),
            ],
            Self::Collections => &[
                (U::App, Some("http::contract::collections::")),
                (U::Web, Some("contract::collections::")),
            ],
            Self::Social => &[
                (
                    U::App,
                    Some("http::contract::tests::follow_contract_tests::"),
                ),
                (
                    U::App,
                    Some(
                        "http::contract::tests::author_contract_matches_profile_and_attribution_fixtures",
                    ),
                ),
                (
                    U::App,
                    Some("http::saved_works::tests::saved_works_contract_fixtures"),
                ),
                (
                    U::App,
                    Some("http::contract::tests::profile_and_avatar_match_provider_fixtures"),
                ),
                (U::App, Some("http::feed::tests::")),
                (
                    U::Web,
                    Some("contract::tests::feed_and_saved_page_decode_provider_fixtures"),
                ),
                (
                    U::Web,
                    Some("contract::tests::profile_and_avatar_use_the_provider_fixtures"),
                ),
                (U::Web, Some("contract::tests::saved_work_contract_")),
                (U::Web, Some("contract::tests::handle_resolver_")),
                (U::Web, Some("contract::tests::author_contract_")),
                (U::Web, Some("contract::wire::tests::")),
            ],
        }
    }

    /// PostgreSQL integration test slices (`--test postgres -- <filter>`) per domain.
    fn pg_slices(self) -> &'static [(UnitOwner, Option<&'static str>)] {
        use UnitOwner as U;
        match self {
            Self::All => &[
                (U::App, None),
                (U::Identity, None),
                (U::Notifications, None),
            ],
            Self::Auth => &[
                (U::App, Some("principal::")),
                (U::App, Some("abuse::")),
                (U::App, Some("automation::")),
                (U::App, Some("account_deletion::")),
                (U::Identity, None),
            ],
            Self::Staff => &[
                (U::App, Some("staff_session::")),
                (U::App, Some("reports::")),
                (U::Identity, Some("session_purpose::")),
            ],
            Self::Publication => &[
                (U::App, Some("publication::")),
                (U::App, Some("publication_policy::")),
                (U::App, Some("publication_state::")),
                (U::App, Some("first_publication::")),
                (U::App, Some("author_delete::")),
                (U::App, Some("author_works::")),
            ],
            Self::Moderation => &[
                (U::App, Some("work_moderation::")),
                (U::App, Some("moderation_queue::")),
                (U::App, Some("post_review::")),
                (U::App, Some("discussion::governance::")),
            ],
            Self::Reports => &[(U::App, Some("reports::"))],
            Self::Discussion => &[(U::App, Some("discussion::"))],
            Self::Drafts => &[
                (U::App, Some("drafts::")),
                (U::App, Some("canonical_document::")),
                (U::App, Some("commit_fence::")),
            ],
            Self::Endorsement => &[(U::App, Some("endorsement::"))],
            Self::Discovery => &[
                (U::App, Some("discovery::")),
                (U::App, Some("discovery_v2::")),
                (U::App, Some("taxonomy::")),
                (U::App, Some("taxonomy_api::")),
                (U::App, Some("author_discovery::")),
            ],
            Self::Notifications => &[
                (U::App, Some("notification::")),
                (U::App, Some("notification_gateway::")),
                (U::Notifications, None),
            ],
            Self::Collections => &[(U::App, Some("collections::"))],
            Self::Social => &[
                (U::App, Some("follow::")),
                (U::App, Some("feed::")),
                (U::App, Some("profile_avatar::")),
                (U::App, Some("profile_works::")),
                (U::App, Some("handle::")),
                (U::App, Some("saved_works::")),
            ],
        }
    }

    fn contract_owners(self) -> Vec<UnitOwner> {
        unique_owners(self.contract_slices())
    }

    fn pg_owners(self) -> Vec<UnitOwner> {
        unique_owners(self.pg_slices())
    }
}

fn unique_owners(slices: &[(UnitOwner, Option<&str>)]) -> Vec<UnitOwner> {
    let mut out = Vec::new();
    for (owner, _) in slices {
        if !out.contains(owner) {
            out.push(*owner);
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiLiveScenario {
    All,
    IdentityRpc,
    StaffSession,
    PasswordCutover,
    GoogleSignIn,
    TwoFactor,
    NotificationsGateway,
    NotificationsWebPush,
    BotLifecycle,
}

impl ApiLiveScenario {
    pub const ALL: [Self; 9] = [
        Self::All,
        Self::IdentityRpc,
        Self::StaffSession,
        Self::PasswordCutover,
        Self::GoogleSignIn,
        Self::TwoFactor,
        Self::NotificationsGateway,
        Self::NotificationsWebPush,
        Self::BotLifecycle,
    ];

    // Run the last-seat check before any other scenario can add an Admin.
    pub const CONCRETE: [Self; 8] = [
        Self::TwoFactor,
        Self::IdentityRpc,
        Self::StaffSession,
        Self::PasswordCutover,
        Self::GoogleSignIn,
        Self::NotificationsGateway,
        Self::NotificationsWebPush,
        Self::BotLifecycle,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::IdentityRpc => "identity-rpc",
            Self::StaffSession => "staff-session",
            Self::PasswordCutover => "password-cutover",
            Self::GoogleSignIn => "google-sign-in",
            Self::TwoFactor => "two-factor",
            Self::NotificationsGateway => "notifications-gateway",
            Self::NotificationsWebPush => "notifications-web-push",
            Self::BotLifecycle => "bot-lifecycle",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|scenario| scenario.name() == raw)
            .ok_or_else(|| {
                let names: Vec<_> = Self::ALL.into_iter().map(Self::name).collect();
                format!(
                    "unknown live API scenario `{raw}`; expected one of: {}",
                    names.join(", ")
                )
            })
    }

    pub fn expand(self) -> Vec<Self> {
        if self == Self::All {
            Self::CONCRETE.to_vec()
        } else {
            vec![self]
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::All => "every headless multi-binary API live scenario",
            Self::IdentityRpc => {
                "real vink-identity Unix socket contract, peer-UID refusal, deadline, automation tokens (also through vink-app serve-api) and Google sign-in up to a refusing proxy"
            }
            Self::StaffSession => {
                "real vink-app serve-api + vink-identity: Staff closed/locked, 2FA, 8h TTL, 5m reauth, isolation, seat/revoke/disable; Guest, Member, Author, editorial mock and in-flight Moderator revocation"
            }
            Self::PasswordCutover => {
                "real vink-app serve-api + vink-identity: retired enrollment routes (404), protected registration and no-store"
            }
            Self::TwoFactor => {
                "real App and Identity: enrollment, four login paths, recovery codes, Staff, reset fixture, disable and deletion on scratch PostgreSQL"
            }
            Self::GoogleSignIn => {
                "real vink-app serve-api + vink-identity built with google-fixture + loopback fixture issuer: gate, callback, five rules, tabs, logout, suspension, rollback; never reaches Google"
            }
            Self::NotificationsWebPush => {
                "real Product sign-in and Web Push Gateway with native Identity, PostgreSQL and a local fake worker"
            }
            Self::NotificationsGateway => {
                "real vink-app serve-api + vink-identity + vink-worker + vink-notifications: authenticated bot submission, Unix sockets, relay, Gateway badge/list/Seen/Read and recovery gate"
            }
            Self::BotLifecycle => {
                "real vink-app serve-api + vink-identity + vink-worker + vink-notifications: #1297 bot lifecycle, editorial rejection, Admin escalation, Moderator withdrawal of r1 beside pending r2, suspension, token rotation, zero evaluator jobs under mock/hybrid/manual, two-token Vietnam midnight quota and Staff member bot refusal"
            }
        }
    }

    /// Every scenario reaches `serve-api`, `identity-rpc` through its bot token step (#1280).
    pub fn needs_app(self) -> bool {
        true
    }

    pub fn needs_identity(self) -> bool {
        // The Notifications Gateway also submits a bot work via Identity.
        true
    }

    /// Also builds the opt-in `google-fixture` Identity and its issuer.
    pub fn needs_google_fixture(self) -> bool {
        matches!(self, Self::All | Self::GoogleSignIn | Self::TwoFactor)
    }

    pub fn needs_worker(self) -> bool {
        self.needs_notifications() || matches!(self, Self::StaffSession)
    }

    pub fn needs_notifications(self) -> bool {
        matches!(
            self,
            Self::All
                | Self::NotificationsGateway
                | Self::NotificationsWebPush
                | Self::BotLifecycle
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiVerifyScope {
    Overview,
    Contract(ApiDomain),
    Pg(ApiDomain),
    Live(ApiLiveScenario),
}

impl ApiVerifyScope {
    pub fn mode_name(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Contract(_) => "contract",
            Self::Pg(_) => "pg",
            Self::Live(_) => "live",
        }
    }

    pub fn command_label(self, filter: Option<&str>) -> String {
        let mut out = match self {
            Self::Overview => "verify api".to_string(),
            Self::Contract(ApiDomain::All) => "verify api contract".to_string(),
            Self::Contract(domain) => format!("verify api contract --domain {}", domain.name()),
            Self::Pg(ApiDomain::All) => "verify api pg --domain all".to_string(),
            Self::Pg(domain) => format!("verify api pg --domain {}", domain.name()),
            Self::Live(scenario) => format!("verify api live --scenario {}", scenario.name()),
        };
        if let Some(filter) = filter {
            write!(out, " --filter {filter:?}").unwrap();
        }
        out
    }

    pub fn tools(self) -> Vec<Tool> {
        let mut tools = vec![Tool::Rust];
        if matches!(self, Self::Overview | Self::Live(_)) {
            tools.push(Tool::Psql);
        }
        tools
    }

    pub fn artifacts(self) -> Vec<Artifact> {
        let scenarios = match self {
            Self::Overview => ApiLiveScenario::CONCRETE.to_vec(),
            Self::Live(scenario) => scenario.expand(),
            Self::Contract(_) | Self::Pg(_) => return Vec::new(),
        };
        let mut artifacts = Vec::new();
        if scenarios.iter().any(|s| s.needs_app()) {
            artifacts.push(Artifact::App);
        }
        if scenarios.iter().any(|s| s.needs_identity()) {
            artifacts.push(Artifact::Identity);
        }
        if scenarios.iter().any(|s| s.needs_worker()) {
            artifacts.push(Artifact::Worker);
        }
        if scenarios.iter().any(|s| s.needs_notifications()) {
            artifacts.push(Artifact::Notifications);
        }
        artifacts
    }

    pub fn services(self) -> Vec<Service> {
        let scenarios = match self {
            Self::Overview => ApiLiveScenario::CONCRETE.to_vec(),
            Self::Live(scenario) => scenario.expand(),
            Self::Contract(_) | Self::Pg(_) => return Vec::new(),
        };
        let mut services = Vec::new();
        if scenarios.iter().any(|s| s.needs_identity()) {
            services.push(Service::Identity);
        }
        if scenarios.iter().any(|s| s.needs_app()) {
            services.push(Service::App);
        }
        if scenarios.iter().any(|s| s.needs_worker()) {
            services.push(Service::Worker);
        }
        if scenarios.iter().any(|s| s.needs_notifications()) {
            services.push(Service::Notifications);
        }
        services
    }

    pub fn databases(self) -> Vec<&'static str> {
        match self {
            Self::Contract(_) => Vec::new(),
            Self::Overview | Self::Pg(_) | Self::Live(_) => vec![TEST_DATABASE_URL],
        }
    }

    pub fn migrations(self) -> Vec<&'static str> {
        let scenarios = match self {
            Self::Overview => ApiLiveScenario::CONCRETE.to_vec(),
            Self::Live(scenario) => scenario.expand(),
            Self::Contract(_) | Self::Pg(_) => return Vec::new(),
        };
        let mut migrations = Vec::new();
        if scenarios.iter().any(|s| s.needs_app()) {
            migrations.push("App scratch");
        }
        if scenarios.iter().any(|s| s.needs_identity()) {
            migrations.push("Identity scratch");
        }
        if scenarios.iter().any(|s| s.needs_notifications()) {
            migrations.push("Notifications scratch");
        }
        migrations
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    Pass,
    Fail,
    NotRun,
    Unsupported,
}

impl StepStatus {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::NotRun => "NOT_RUN",
            Self::Unsupported => "UNSUPPORTED",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOutcome {
    pub id: String,
    pub status: StepStatus,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedCheck {
    pub id: String,
    pub kind: &'static str,
    pub owner: String,
    pub command: String,
    pub cost: &'static str,
    pub boundary: &'static str,
    pub prerequisites: Vec<&'static str>,
}

const ALWAYS_EXCLUDED: [&str; 6] = [
    "WASM build (wasm32-unknown-unknown, wasm-bindgen)",
    "Chrome / headless browser regression (verify web, verify preview)",
    "Tailwind CSS and editor JS bundles",
    "Compose Multiplatform / native hosts (ui-preview cmp|android|ios)",
    "Kani / Quint formal models (verify kani, verify discussion, verify expressions)",
    "production Staff activation, external mail (Resend) and real AI moderation (MOD-06)",
];

fn planned_checks(scope: ApiVerifyScope, filter: Option<&str>) -> Vec<PlannedCheck> {
    let mut checks = Vec::new();
    let push_static_api = |checks: &mut Vec<PlannedCheck>| {
        checks.push(PlannedCheck {
            id: "static:api".into(),
            kind: "static",
            owner: "vink-app / docs/api".into(),
            command: "cargo xtask verify static api".into(),
            cost: "unit (api_reference + App and RPC router mount probes, no DB)",
            boundary: "static catalog/fixture validation + in-memory Axum router",
            prerequisites: vec!["rust"],
        });
    };
    let push_contract =
        |checks: &mut Vec<PlannedCheck>, domain: ApiDomain, custom: Option<&str>| {
            if domain == ApiDomain::All && custom.is_none() {
                push_static_api(checks);
            }
            if let Some(custom) = custom {
                for owner in domain.contract_owners() {
                    let args = verify::unit_args(owner, None, Some(custom));
                    checks.push(PlannedCheck {
                        id: format!("contract:{}:{custom}", owner.name()),
                        kind: "contract",
                        owner: owner.package().into(),
                        command: format!("cargo {}", verify::display_args(&args)),
                        cost: "unit (native host Rust test target, require_runnable, no DB/WASM)",
                        boundary: "pure Rust provider/consumer fixture parity",
                        prerequisites: vec!["rust"],
                    });
                }
            } else {
                for (owner, slice) in domain.contract_slices() {
                    let args = verify::unit_args(*owner, None, *slice);
                    let label = slice.unwrap_or("all");
                    checks.push(PlannedCheck {
                        id: format!("contract:{}:{label}", owner.name()),
                        kind: "contract",
                        owner: owner.package().into(),
                        command: format!("cargo {}", verify::display_args(&args)),
                        cost: "unit (native host Rust test target, require_runnable, no DB/WASM)",
                        boundary: "pure Rust provider/consumer fixture parity",
                        prerequisites: vec!["rust"],
                    });
                }
            }
        };
    let push_pg = |checks: &mut Vec<PlannedCheck>, domain: ApiDomain, custom: Option<&str>| {
        if let Some(custom) = custom {
            for owner in domain.pg_owners() {
                let args = verify::postgres_args(owner, Some(custom));
                checks.push(PlannedCheck {
                    id: format!("pg:{}:{custom}", owner.name()),
                    kind: "pg",
                    owner: owner.package().into(),
                    command: format!("cargo {}", verify::display_args(&args)),
                    cost: "postgres (compile/link postgres test target + disposable scratch DB)",
                    boundary: "real PostgreSQL transactions, locks and in-process HTTP router",
                    prerequisites: vec!["rust", TEST_DATABASE_URL],
                });
            }
        } else {
            for (owner, slice) in domain.pg_slices() {
                let args = verify::postgres_args(*owner, *slice);
                let label = slice.unwrap_or("all");
                checks.push(PlannedCheck {
                    id: format!("pg:{}:{label}", owner.name()),
                    kind: "pg",
                    owner: owner.package().into(),
                    command: format!("cargo {}", verify::display_args(&args)),
                    cost: "postgres (compile/link postgres test target + disposable scratch DB)",
                    boundary: "real PostgreSQL transactions, locks and in-process HTTP router",
                    prerequisites: vec!["rust", TEST_DATABASE_URL],
                });
            }
        }
    };
    let push_live = |checks: &mut Vec<PlannedCheck>, scenario: ApiLiveScenario| {
        for concrete in scenario.expand() {
            checks.push(PlannedCheck {
                id: format!("live:{}", concrete.name()),
                kind: "live",
                owner: match concrete {
                    ApiLiveScenario::IdentityRpc => "vink-app (serve-api) + vink-identity".into(),
                    ApiLiveScenario::StaffSession => "vink-app (serve-api) + vink-identity + vink-worker".into(),
                    ApiLiveScenario::PasswordCutover => {
                        "vink-app (serve-api) + vink-identity".into()
                    }
                    ApiLiveScenario::TwoFactor => "vink-app (serve-api), vink-identity, loopback Google issuer, reset fixtures, Python 3 and curl".into(),
                    ApiLiveScenario::GoogleSignIn => {
                        "vink-app (serve-api) + vink-identity (google-fixture)".into()
                    }
                    ApiLiveScenario::NotificationsGateway => {
                        "vink-app (serve-api) + vink-identity + vink-worker + vink-notifications".into()
                    }
                    ApiLiveScenario::NotificationsWebPush => "vink-app (serve-api) + vink-identity + vink-notifications".into(),
                    ApiLiveScenario::BotLifecycle => {
                        "vink-app (serve-api) + vink-identity + vink-worker + vink-notifications".into()
                    }
                    ApiLiveScenario::All => unreachable!(),
                },
                command: format!(
                    "cargo xtask verify api live --scenario {}",
                    concrete.name()
                ),
                cost: "live-api (API-only binaries without SSR/WASM + loopback scratch PG + Unix sockets)",
                boundary: concrete.summary(),
                prerequisites: vec!["rust", "psql", TEST_DATABASE_URL],
            });
        }
    };

    match scope {
        ApiVerifyScope::Overview => {
            push_contract(&mut checks, ApiDomain::All, None);
            push_pg(&mut checks, ApiDomain::All, None);
            push_live(&mut checks, ApiLiveScenario::All);
        }
        ApiVerifyScope::Contract(domain) => push_contract(&mut checks, domain, filter),
        ApiVerifyScope::Pg(domain) => push_pg(&mut checks, domain, filter),
        ApiVerifyScope::Live(scenario) => push_live(&mut checks, scenario),
    }
    checks
}

fn not_selected(scope: ApiVerifyScope) -> Vec<String> {
    let mut excluded: Vec<String> = ALWAYS_EXCLUDED.into_iter().map(str::to_string).collect();
    match scope {
        ApiVerifyScope::Overview => {}
        ApiVerifyScope::Contract(domain) => {
            excluded.push("PostgreSQL scratch tests (verify api pg)".into());
            excluded.push("live multi-binary scenarios (verify api live)".into());
            if domain != ApiDomain::All {
                let others: Vec<_> = ApiDomain::CONCRETE
                    .into_iter()
                    .filter(|d| *d != domain)
                    .map(ApiDomain::name)
                    .collect();
                excluded.push(format!("other contract domains: {}", others.join(", ")));
            }
        }
        ApiVerifyScope::Pg(domain) => {
            excluded.push("pure contract unit slices (verify api contract)".into());
            excluded.push("live multi-binary scenarios (verify api live)".into());
            if domain != ApiDomain::All {
                let others: Vec<_> = ApiDomain::CONCRETE
                    .into_iter()
                    .filter(|d| *d != domain)
                    .map(ApiDomain::name)
                    .collect();
                excluded.push(format!("other PostgreSQL domains: {}", others.join(", ")));
            }
        }
        ApiVerifyScope::Live(scenario) => {
            excluded.push("pure contract unit slices (verify api contract)".into());
            excluded.push("PostgreSQL owner integration targets (verify api pg)".into());
            let selected = scenario.expand();
            let others: Vec<_> = ApiLiveScenario::CONCRETE
                .into_iter()
                .filter(|s| !selected.contains(s))
                .map(ApiLiveScenario::name)
                .collect();
            if !others.is_empty() {
                excluded.push(format!("other live scenarios: {}", others.join(", ")));
            }
        }
    }
    excluded
}

pub fn describe(scope: ApiVerifyScope, filter: Option<&str>) -> String {
    let checks = planned_checks(scope, filter);
    let excluded = not_selected(scope);
    let tools: Vec<_> = scope.tools().into_iter().map(Tool::name).collect();
    let artifacts: Vec<_> = scope.artifacts().into_iter().map(Artifact::name).collect();
    let services: Vec<_> = scope.services().into_iter().map(Service::name).collect();
    let databases = scope.databases();
    let cost_classes: BTreeSet<_> = checks.iter().map(|c| c.kind).collect();
    let cost_summary: Vec<_> = cost_classes.into_iter().collect();

    let mut out = String::new();
    writeln!(
        out,
        "verify api plan ({}) — status: NOT_RUN (plan only; no test execution or DB access)",
        scope.command_label(filter)
    )
    .unwrap();
    writeln!(
        out,
        "bootstrap: cargo xtask compiles/links its own tool before dispatch; --plan does not run Cargo, psql or database probes"
    )
    .unwrap();
    writeln!(
        out,
        "prerequisites: tools={tools:?}; artifacts={artifacts:?}; services={services:?}; databases(values hidden)={databases:?}"
    )
    .unwrap();
    writeln!(
        out,
        "cost: {} selected check(s) across layers {:?}; run heavy lanes via `./tools/local-budget run -- ...`",
        checks.len(),
        cost_summary
    )
    .unwrap();
    writeln!(
        out,
        "zero-test guard: require_runnable refuses any selector matching 0 runnable tests"
    )
    .unwrap();
    writeln!(out, "\nselected checks ({}):", checks.len()).unwrap();
    for (index, check) in checks.iter().enumerate() {
        writeln!(out, "{:>3}. [{}] {}", index + 1, check.id, check.command).unwrap();
        writeln!(out, "     owner: {}", check.owner).unwrap();
        writeln!(out, "     cost: {}", check.cost).unwrap();
        writeln!(out, "     boundary: {}", check.boundary).unwrap();
        writeln!(out, "     needs: {:?}", check.prerequisites).unwrap();
    }
    writeln!(out, "\nnot selected:").unwrap();
    for item in excluded {
        writeln!(out, "  - {item}").unwrap();
    }
    writeln!(
        out,
        "\nevidence: NOT_RUN. Run `cargo xtask {}` to execute.",
        scope.command_label(filter)
    )
    .unwrap();
    out
}

pub fn describe_json(scope: ApiVerifyScope, filter: Option<&str>) -> Value {
    let checks: Vec<_> = planned_checks(scope, filter)
        .into_iter()
        .map(|check| {
            json!({
                "id": check.id,
                "kind": check.kind,
                "owner": check.owner,
                "command": check.command,
                "cost": check.cost,
                "boundary": check.boundary,
                "prerequisites": check.prerequisites,
            })
        })
        .collect();
    let cost_classes: BTreeSet<_> = checks.iter().filter_map(|c| c["kind"].as_str()).collect();
    json!({
        "schema_version": 1,
        "command": scope.command_label(filter),
        "mode": scope.mode_name(),
        "status": "NOT_RUN",
        "zero_test_guard": "require_runnable",
        "prerequisites": {
            "tools": scope.tools().into_iter().map(Tool::name).collect::<Vec<_>>(),
            "artifacts": scope.artifacts().into_iter().map(Artifact::name).collect::<Vec<_>>(),
            "services": scope.services().into_iter().map(Service::name).collect::<Vec<_>>(),
            "databases": scope.databases(),
        },
        "cost": {
            "selected_count": checks.len(),
            "layers": cost_classes,
            "local_budget_supported": true,
        },
        "selected_checks": checks,
        "not_selected": not_selected(scope),
    })
}

pub fn render_summary(command: &str, outcomes: &[StepOutcome]) -> (String, ExitCode) {
    let mut out = format!("\nverify api summary ({command})\n");
    for outcome in outcomes {
        writeln!(
            out,
            "  {:<11} {}: {}",
            outcome.status.name(),
            outcome.id,
            redact_sensitive(&outcome.detail)
        )
        .unwrap();
    }
    let has_fail = outcomes.iter().any(|o| o.status == StepStatus::Fail);
    let has_pass = outcomes.iter().any(|o| o.status == StepStatus::Pass);
    let has_incomplete = outcomes
        .iter()
        .any(|o| matches!(o.status, StepStatus::NotRun | StepStatus::Unsupported));
    let (label, code) = if has_fail || outcomes.is_empty() {
        ("FAIL", ExitCode::FAILURE)
    } else if has_incomplete || !has_pass {
        (
            "PARTIAL (some checks NOT_RUN or UNSUPPORTED; not a PASS)",
            ExitCode::from(3),
        )
    } else {
        (
            "PASS (selected headless API checks only; WASM/Chrome NOT_RUN)",
            ExitCode::SUCCESS,
        )
    };
    writeln!(out, "overall: {label}").unwrap();
    (out, code)
}

fn mark_remaining_not_run(outcomes: &mut Vec<StepOutcome>, checks: &[PlannedCheck], reason: &str) {
    let seen: BTreeSet<String> = outcomes.iter().map(|o| o.id.clone()).collect();
    for check in checks {
        if !seen.contains(&check.id) {
            outcomes.push(StepOutcome {
                id: check.id.clone(),
                status: StepStatus::NotRun,
                detail: reason.into(),
            });
        }
    }
}

pub fn execute(scope: ApiVerifyScope, filter: Option<&str>, env: &Env) -> Result<ExitCode, String> {
    let command = scope.command_label(filter);
    let checks = planned_checks(scope, filter);
    if checks.is_empty() {
        return Err("verify api selected zero checks; refusing empty PASS".into());
    }
    let mut outcomes = Vec::new();
    match scope {
        ApiVerifyScope::Overview => {
            execute_contract(ApiDomain::All, None, &mut outcomes);
            if outcomes.iter().any(|o| o.status == StepStatus::Fail) {
                mark_remaining_not_run(
                    &mut outcomes,
                    &checks,
                    "skipped after earlier contract failure",
                );
            } else {
                execute_pg(ApiDomain::All, None, env, &mut outcomes);
                if outcomes.iter().any(|o| o.status == StepStatus::Fail) {
                    mark_remaining_not_run(
                        &mut outcomes,
                        &checks,
                        "skipped after earlier PostgreSQL failure",
                    );
                } else {
                    execute_live(ApiLiveScenario::All, env, &mut outcomes);
                }
            }
        }
        ApiVerifyScope::Contract(domain) => {
            execute_contract(domain, filter, &mut outcomes);
        }
        ApiVerifyScope::Pg(domain) => {
            execute_pg(domain, filter, env, &mut outcomes);
        }
        ApiVerifyScope::Live(scenario) => {
            execute_live(scenario, env, &mut outcomes);
        }
    }
    let (summary, code) = render_summary(&command, &outcomes);
    print!("{summary}");
    if code == ExitCode::SUCCESS || code == ExitCode::from(3) {
        Ok(code)
    } else {
        Err(format!("{command} did not pass"))
    }
}

fn execute_contract(domain: ApiDomain, custom: Option<&str>, outcomes: &mut Vec<StepOutcome>) {
    if let Some(custom) = custom {
        let owners = domain.contract_owners();
        let mut matched_owners = Vec::new();
        let mut total_runnable = 0usize;
        let mut total_ignored = 0usize;
        for owner in &owners {
            let args = verify::unit_args(*owner, None, Some(custom));
            let total = match verify::listed_tests(&args, false) {
                Ok(n) => n,
                Err(error) => {
                    outcomes.push(StepOutcome {
                        id: format!("contract:{}:{custom}", owner.name()),
                        status: StepStatus::Fail,
                        detail: error,
                    });
                    return;
                }
            };
            let ignored = match verify::listed_tests(&args, true) {
                Ok(n) => n,
                Err(error) => {
                    outcomes.push(StepOutcome {
                        id: format!("contract:{}:{custom}", owner.name()),
                        status: StepStatus::Fail,
                        detail: error,
                    });
                    return;
                }
            };
            let runnable = total.saturating_sub(ignored);
            total_runnable += runnable;
            total_ignored += ignored;
            matched_owners.push((*owner, runnable));
        }
        if total_runnable == 0 {
            let reason = if total_ignored > 0 {
                "selection matched zero runnable tests (only ignored tests); refusing empty PASS"
            } else {
                "selection matched zero tests; refusing empty PASS"
            };
            for owner in &owners {
                outcomes.push(StepOutcome {
                    id: format!("contract:{}:{custom}", owner.name()),
                    status: StepStatus::Fail,
                    detail: reason.into(),
                });
            }
            return;
        }
        let mut failed = false;
        for (owner, runnable) in matched_owners {
            let id = format!("contract:{}:{custom}", owner.name());
            if failed {
                outcomes.push(StepOutcome {
                    id,
                    status: StepStatus::NotRun,
                    detail: "skipped after earlier failure".into(),
                });
                continue;
            }
            if runnable == 0 {
                outcomes.push(StepOutcome {
                    id,
                    status: StepStatus::NotRun,
                    detail: format!(
                        "0 matching tests in {}; matched in another domain owner",
                        owner.package()
                    ),
                });
                continue;
            }
            let started = Instant::now();
            match verify::unit(owner, None, Some(custom)) {
                Ok(()) => outcomes.push(StepOutcome {
                    id,
                    status: StepStatus::Pass,
                    detail: format!(
                        "{:.2}s ({runnable} runnable)",
                        started.elapsed().as_secs_f64()
                    ),
                }),
                Err(error) => {
                    failed = true;
                    outcomes.push(StepOutcome {
                        id,
                        status: StepStatus::Fail,
                        detail: error,
                    });
                }
            }
        }
        // A custom filter that matched runnable tests in at least one domain owner is a valid PASS
        // when every matching owner passed; filter out the non-matching owner `NOT_RUN` notes only
        // after checking that no matching owner failed.
        if !failed {
            outcomes.retain(|o| o.status != StepStatus::NotRun);
        }
        return;
    }

    let mut steps: Vec<StepTask> = Vec::new();
    if domain == ApiDomain::All {
        steps.push((
            "static:api".into(),
            Box::new(|| {
                let started = Instant::now();
                verify::static_checks(verify::StaticScope::Api)?;
                Ok(format!("{:.2}s", started.elapsed().as_secs_f64()))
            }),
        ));
    }
    for (owner, slice) in domain.contract_slices() {
        let owner = *owner;
        let slice = *slice;
        let id = format!("contract:{}:{}", owner.name(), slice.unwrap_or("all"));
        steps.push((
            id,
            Box::new(move || {
                let started = Instant::now();
                let args = verify::unit_args(owner, None, slice);
                let runnable = verify::require_runnable(&args)?;
                let mut command = process::cargo(&root());
                command.args(&args);
                env::clear_capabilities(&mut command);
                process::run(&mut command, "verify api contract slice")?;
                Ok(format!(
                    "{:.2}s ({runnable} runnable)",
                    started.elapsed().as_secs_f64()
                ))
            }),
        ));
    }
    run_steps(steps, outcomes);
}

fn execute_pg(domain: ApiDomain, custom: Option<&str>, env: &Env, outcomes: &mut Vec<StepOutcome>) {
    let threads = env.get("RUST_TEST_THREADS").unwrap_or_else(|| "2".into());
    if !threads.parse::<usize>().is_ok_and(|n| n > 0) {
        outcomes.push(StepOutcome {
            id: "prerequisite:RUST_TEST_THREADS".into(),
            status: StepStatus::Fail,
            detail: "RUST_TEST_THREADS must be a positive integer".into(),
        });
        return;
    }
    // Discover runnable tests BEFORE probing PostgreSQL so 0-test filters fail immediately without DB access.
    let slices: Vec<(UnitOwner, Option<&str>)> = match custom {
        Some(custom) => domain
            .pg_owners()
            .into_iter()
            .map(|o| (o, Some(custom)))
            .collect(),
        None => domain.pg_slices().to_vec(),
    };
    let mut runnable_slices: Vec<(UnitOwner, Option<&str>, usize)> = Vec::new();
    let mut total_runnable = 0usize;
    let mut total_ignored = 0usize;
    for (idx, (owner, filter)) in slices.iter().enumerate() {
        let id = format!("pg:{}:{}", owner.name(), filter.unwrap_or("all"));
        let args = verify::postgres_args(*owner, *filter);
        if custom.is_none() {
            match verify::require_runnable(&args) {
                Ok(runnable) => {
                    total_runnable += runnable;
                    runnable_slices.push((*owner, *filter, runnable));
                }
                Err(error) => {
                    outcomes.push(StepOutcome {
                        id,
                        status: StepStatus::Fail,
                        detail: error,
                    });
                    for (rest_owner, rest_filter) in slices.iter().skip(idx + 1) {
                        outcomes.push(StepOutcome {
                            id: format!(
                                "pg:{}:{}",
                                rest_owner.name(),
                                rest_filter.unwrap_or("all")
                            ),
                            status: StepStatus::NotRun,
                            detail: "skipped after zero-test or discovery failure".into(),
                        });
                    }
                    return;
                }
            }
        } else {
            let total = match verify::listed_tests(&args, false) {
                Ok(n) => n,
                Err(error) => {
                    outcomes.push(StepOutcome {
                        id,
                        status: StepStatus::Fail,
                        detail: error,
                    });
                    for (rest_owner, rest_filter) in slices.iter().skip(idx + 1) {
                        outcomes.push(StepOutcome {
                            id: format!(
                                "pg:{}:{}",
                                rest_owner.name(),
                                rest_filter.unwrap_or("all")
                            ),
                            status: StepStatus::NotRun,
                            detail: "skipped after discovery failure".into(),
                        });
                    }
                    return;
                }
            };
            let ignored = match verify::listed_tests(&args, true) {
                Ok(n) => n,
                Err(error) => {
                    outcomes.push(StepOutcome {
                        id,
                        status: StepStatus::Fail,
                        detail: error,
                    });
                    for (rest_owner, rest_filter) in slices.iter().skip(idx + 1) {
                        outcomes.push(StepOutcome {
                            id: format!(
                                "pg:{}:{}",
                                rest_owner.name(),
                                rest_filter.unwrap_or("all")
                            ),
                            status: StepStatus::NotRun,
                            detail: "skipped after discovery failure".into(),
                        });
                    }
                    return;
                }
            };
            let runnable = total.saturating_sub(ignored);
            total_runnable += runnable;
            total_ignored += ignored;
            if runnable > 0 {
                runnable_slices.push((*owner, *filter, runnable));
            }
        }
    }
    if total_runnable == 0 {
        let reason = if total_ignored > 0 {
            "selection matched zero runnable tests (only ignored tests); refusing empty PASS"
        } else {
            "selection matched zero tests; refusing empty PASS"
        };
        for (owner, filter) in &slices {
            outcomes.push(StepOutcome {
                id: format!("pg:{}:{}", owner.name(), filter.unwrap_or("all")),
                status: StepStatus::Fail,
                detail: reason.into(),
            });
        }
        return;
    }

    let Some(url) = env.get(TEST_DATABASE_URL) else {
        outcomes.push(StepOutcome {
            id: format!("prerequisite:{TEST_DATABASE_URL}"),
            status: StepStatus::Fail,
            detail: TEST_DATABASE_URL_MISSING.into(),
        });
        for (owner, filter, _) in &runnable_slices {
            outcomes.push(StepOutcome {
                id: format!("pg:{}:{}", owner.name(), filter.unwrap_or("all")),
                status: StepStatus::NotRun,
                detail: format!("{TEST_DATABASE_URL} not set"),
            });
        }
        return;
    };
    if let Err(error) = PgUrl::parse(&url).and_then(|parsed| {
        parsed.is_loopback().then_some(()).ok_or_else(|| {
            format!("{TEST_DATABASE_URL} must target a loopback PostgreSQL host for verify api pg")
        })
    }) {
        outcomes.push(StepOutcome {
            id: format!("prerequisite:{TEST_DATABASE_URL}"),
            status: StepStatus::Fail,
            detail: error,
        });
        for (owner, filter, _) in &runnable_slices {
            outcomes.push(StepOutcome {
                id: format!("pg:{}:{}", owner.name(), filter.unwrap_or("all")),
                status: StepStatus::NotRun,
                detail: "loopback scratch prerequisite failed".into(),
            });
        }
        return;
    }
    if let Err(error) = doctor::probe_database(&url) {
        outcomes.push(StepOutcome {
            id: format!("prerequisite:{TEST_DATABASE_URL}"),
            status: StepStatus::Fail,
            detail: error,
        });
        for (owner, filter, _) in &runnable_slices {
            outcomes.push(StepOutcome {
                id: format!("pg:{}:{}", owner.name(), filter.unwrap_or("all")),
                status: StepStatus::NotRun,
                detail: "PostgreSQL unavailable".into(),
            });
        }
        return;
    }
    let _scratch_lock = match lifecycle::ScratchLock::acquire(&url) {
        Ok(lock) => lock,
        Err(error) => {
            outcomes.push(StepOutcome {
                id: "prerequisite:scratch-lock".into(),
                status: StepStatus::Fail,
                detail: error,
            });
            for (owner, filter, _) in &runnable_slices {
                outcomes.push(StepOutcome {
                    id: format!("pg:{}:{}", owner.name(), filter.unwrap_or("all")),
                    status: StepStatus::NotRun,
                    detail: "scratch lock busy".into(),
                });
            }
            return;
        }
    };

    let threads_arg = format!("--test-threads={threads}");
    let mut failed = false;
    for (owner, filter, runnable) in runnable_slices {
        let id = format!("pg:{}:{}", owner.name(), filter.unwrap_or("all"));
        if failed {
            outcomes.push(StepOutcome {
                id,
                status: StepStatus::NotRun,
                detail: "skipped after earlier failure".into(),
            });
            continue;
        }
        let started = Instant::now();
        let mut tests = process::cargo(&root());
        let args = verify::postgres_args(owner, filter);
        println!("==> cargo {} {threads_arg}", verify::display_args(&args));
        tests.args(args).arg(&threads_arg);
        env::clear_capabilities(&mut tests);
        env.copy(&mut tests, &["VINK_PG_BIN"]);
        tests.env("DATABASE_URL", &url);
        match process::run(&mut tests, &id) {
            Ok(()) => outcomes.push(StepOutcome {
                id,
                status: StepStatus::Pass,
                detail: format!(
                    "{:.2}s ({runnable} runnable)",
                    started.elapsed().as_secs_f64()
                ),
            }),
            Err(error) => {
                failed = true;
                outcomes.push(StepOutcome {
                    id,
                    status: StepStatus::Fail,
                    detail: error,
                });
            }
        }
    }
}

fn execute_live(scenario: ApiLiveScenario, env: &Env, outcomes: &mut Vec<StepOutcome>) {
    let concrete = scenario.expand();
    if !cfg!(unix) {
        for item in concrete {
            outcomes.push(StepOutcome {
                id: format!("live:{}", item.name()),
                status: StepStatus::Unsupported,
                detail: "Unix domain sockets are required for headless live API scenarios".into(),
            });
        }
        return;
    }
    let Some(url) = env.get(TEST_DATABASE_URL) else {
        outcomes.push(StepOutcome {
            id: format!("prerequisite:{TEST_DATABASE_URL}"),
            status: StepStatus::Fail,
            detail: TEST_DATABASE_URL_MISSING.into(),
        });
        for item in concrete {
            outcomes.push(StepOutcome {
                id: format!("live:{}", item.name()),
                status: StepStatus::NotRun,
                detail: format!("{TEST_DATABASE_URL} not set"),
            });
        }
        return;
    };
    let prereq = PgUrl::parse(&url)
        .map_err(|e| format!("{TEST_DATABASE_URL}: {e}"))
        .and_then(|parsed| {
            parsed.is_loopback().then_some(()).ok_or_else(|| {
                format!(
                    "{TEST_DATABASE_URL} must target a loopback PostgreSQL host for verify api live"
                )
            })
        })
        .and_then(|()| provision::psql_version().map(|_| ()))
        .and_then(|()| doctor::probe_database(&url));
    if let Err(error) = prereq {
        outcomes.push(StepOutcome {
            id: "prerequisite:live-scratch".into(),
            status: StepStatus::Fail,
            detail: error,
        });
        for item in concrete {
            outcomes.push(StepOutcome {
                id: format!("live:{}", item.name()),
                status: StepStatus::NotRun,
                detail: "live scratch prerequisites failed".into(),
            });
        }
        return;
    }

    // Build ONLY the API-only binaries required by the selected scenarios (never WASM/SSR/Chrome).
    let needs_app = concrete.iter().any(|s| s.needs_app());
    let needs_identity = concrete.iter().any(|s| s.needs_identity());
    let needs_notifications = concrete.iter().any(|s| s.needs_notifications());
    let needs_worker = concrete.iter().any(|s| s.needs_worker());
    let build_result = (|| -> Result<(), String> {
        if needs_app {
            build::api(false)?;
        }
        // Before the default Identity binary, which it overwrites.
        if concrete.iter().any(|s| s.needs_google_fixture()) {
            build::identity_google_fixture()?;
        }
        if concrete.contains(&ApiLiveScenario::TwoFactor) {
            build::reset_fixtures()?;
        }
        if needs_identity {
            build::binary(Artifact::Identity, false)?;
        }
        if needs_worker {
            build::binary(Artifact::Worker, false)?;
        }
        if needs_notifications {
            build::binary(Artifact::Notifications, false)?;
        }
        Ok(())
    })();
    if let Err(error) = build_result {
        outcomes.push(StepOutcome {
            id: "build:api-binaries".into(),
            status: StepStatus::Fail,
            detail: error,
        });
        for item in concrete {
            outcomes.push(StepOutcome {
                id: format!("live:{}", item.name()),
                status: StepStatus::NotRun,
                detail: "API binary build failed".into(),
            });
        }
        return;
    }

    let _scratch_lock = match lifecycle::ScratchLock::acquire(&url) {
        Ok(lock) => lock,
        Err(error) => {
            outcomes.push(StepOutcome {
                id: "prerequisite:scratch-lock".into(),
                status: StepStatus::Fail,
                detail: error,
            });
            for item in concrete {
                outcomes.push(StepOutcome {
                    id: format!("live:{}", item.name()),
                    status: StepStatus::NotRun,
                    detail: "scratch lock busy".into(),
                });
            }
            return;
        }
    };
    let root_dir = root();
    let cluster = match provision::ScratchCluster::provision(&root_dir, &url, "vink_verify_api") {
        Ok(cluster) => cluster,
        Err(error) => {
            outcomes.push(StepOutcome {
                id: "scratch:provision".into(),
                status: StepStatus::Fail,
                detail: error,
            });
            for item in concrete {
                outcomes.push(StepOutcome {
                    id: format!("live:{}", item.name()),
                    status: StepStatus::NotRun,
                    detail: "scratch provisioning failed".into(),
                });
            }
            return;
        }
    };
    let migrated = (|| -> Result<(), String> {
        if needs_app {
            cluster.migrate_app(&root_dir)?;
            cluster.seed_app(&root_dir)?;
        }
        if needs_identity {
            cluster.migrate_identity(&root_dir)?;
        }
        if needs_notifications {
            cluster.migrate_notifications(&root_dir)?;
        }
        Ok(())
    })();
    if let Err(error) = migrated {
        let _ = cluster.cleanup();
        outcomes.push(StepOutcome {
            id: "scratch:migrate".into(),
            status: StepStatus::Fail,
            detail: error,
        });
        for item in concrete {
            outcomes.push(StepOutcome {
                id: format!("live:{}", item.name()),
                status: StepStatus::NotRun,
                detail: "scratch migration failed".into(),
            });
        }
        return;
    }

    let id_scratch = cluster.identity_scratch(&root_dir);
    let notif_scratch = cluster.notifications_scratch(&root_dir);
    let mut failed = false;
    for item in concrete {
        let id = format!("live:{}", item.name());
        if failed {
            outcomes.push(StepOutcome {
                id,
                status: StepStatus::NotRun,
                detail: "skipped after earlier failure".into(),
            });
            continue;
        }
        let started = Instant::now();
        let result = match item {
            ApiLiveScenario::IdentityRpc
            | ApiLiveScenario::StaffSession
            | ApiLiveScenario::PasswordCutover
            | ApiLiveScenario::TwoFactor
            | ApiLiveScenario::GoogleSignIn => identity::verify_live(&id_scratch, item.name()),
            ApiLiveScenario::NotificationsGateway => {
                notifications::verify_live_gateway(&notif_scratch, &id_scratch)
            }
            ApiLiveScenario::NotificationsWebPush => {
                identity::verify_live_push(&id_scratch, &notif_scratch)
            }
            ApiLiveScenario::BotLifecycle => {
                identity::verify_live_bot_lifecycle(&id_scratch, &notif_scratch)
            }
            ApiLiveScenario::All => unreachable!(),
        };
        match result {
            Ok(()) => outcomes.push(StepOutcome {
                id,
                status: StepStatus::Pass,
                detail: format!("{:.2}s", started.elapsed().as_secs_f64()),
            }),
            Err(error) => {
                failed = true;
                outcomes.push(StepOutcome {
                    id,
                    status: StepStatus::Fail,
                    detail: error,
                });
            }
        }
    }
    if let Err(error) = cluster.cleanup() {
        outcomes.push(StepOutcome {
            id: "scratch:cleanup".into(),
            status: StepStatus::Fail,
            detail: error,
        });
    }
}

type StepTask = (String, Box<dyn FnOnce() -> Result<String, String>>);

fn run_steps(steps: Vec<StepTask>, outcomes: &mut Vec<StepOutcome>) {
    let mut failed = false;
    for (id, run) in steps {
        if failed {
            outcomes.push(StepOutcome {
                id,
                status: StepStatus::NotRun,
                detail: "skipped after earlier failure".into(),
            });
            continue;
        }
        match run() {
            Ok(detail) => outcomes.push(StepOutcome {
                id,
                status: StepStatus::Pass,
                detail,
            }),
            Err(error) => {
                failed = true;
                outcomes.push(StepOutcome {
                    id,
                    status: StepStatus::Fail,
                    detail: error,
                });
            }
        }
    }
}

/// Validates a local Staff origin for `dev api --auth identity --staff` (fail closed).
/// Must be `http://` on a loopback host (`localhost`, `*.localhost`, or loopback IP) and use a
/// different host than `public_origin` (cookies are not isolated by port).
pub(crate) fn validate_local_staff_origin(
    raw: &str,
    public_origin: &str,
) -> Result<String, String> {
    let origin = raw.trim_end_matches('/');
    let rest = origin.strip_prefix("http://").ok_or_else(|| {
        "VINK_STAFF_ORIGIN: local --staff requires an http:// loopback origin".to_string()
    })?;
    if rest.is_empty()
        || rest.contains(['/', '?', '#', '@'])
        || rest.chars().any(char::is_whitespace)
    {
        return Err(
            "VINK_STAFF_ORIGIN: expected http://<loopback-host>[:port] without path or userinfo"
                .into(),
        );
    }
    let host = origin_host_and_port(rest)?;
    if !is_loopback_host(host) {
        return Err(format!(
            "VINK_STAFF_ORIGIN: `{host}` is not a loopback host (allowed: localhost, *.localhost, 127.0.0.0/8, [::1])"
        ));
    }
    let public_trimmed = public_origin.trim_end_matches('/');
    let public_host = public_trimmed
        .strip_prefix("http://")
        .or_else(|| public_trimmed.strip_prefix("https://"))
        .and_then(|value| origin_host_and_port(value).ok())
        .ok_or_else(|| {
            "VINK_PUBLIC_ORIGIN: invalid origin while validating VINK_STAFF_ORIGIN isolation"
                .to_string()
        })?;
    if hosts_match(host, public_host) {
        return Err(
            "VINK_STAFF_ORIGIN: must use a different host than VINK_PUBLIC_ORIGIN (cookies are not isolated by port)"
                .into(),
        );
    }
    Ok(origin.to_string())
}

fn hosts_match(a: &str, b: &str) -> bool {
    let canonical = |ip: std::net::IpAddr| match ip {
        std::net::IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, std::net::IpAddr::V4),
        std::net::IpAddr::V4(_) => ip,
    };
    match (a.parse::<std::net::IpAddr>(), b.parse::<std::net::IpAddr>()) {
        (Ok(ip_a), Ok(ip_b)) => canonical(ip_a) == canonical(ip_b),
        _ => a.eq_ignore_ascii_case(b),
    }
}

fn origin_host_and_port(authority: &str) -> Result<&str, String> {
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (host, rest) = v6
            .split_once(']')
            .ok_or("VINK_STAFF_ORIGIN: unterminated IPv6 host")?;
        let port = if rest.is_empty() {
            None
        } else {
            Some(
                rest.strip_prefix(':')
                    .ok_or("VINK_STAFF_ORIGIN: unexpected characters after IPv6 host")?,
            )
        };
        (host, port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        (host, Some(port))
    } else {
        (authority, None)
    };
    if host.is_empty() {
        return Err("VINK_STAFF_ORIGIN: missing host".into());
    }
    if let Some(port) = port
        && (!port.bytes().all(|b| b.is_ascii_digit())
            || port.parse::<u16>().ok().filter(|p| *p != 0).is_none())
    {
        return Err("VINK_STAFF_ORIGIN: invalid port".into());
    }
    Ok(host)
}

fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Some(prefix) = host.to_ascii_lowercase().strip_suffix(".localhost") {
        return !prefix.is_empty()
            && prefix.split('.').all(|label| {
                !label.is_empty()
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            });
    }
    host.parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

/// Validates a PostgreSQL URL for `dev api --auth identity --staff` (fail closed without echoing
/// credentials or URLs).
pub(crate) fn validate_scratch_database_url(key: &str, url: &str) -> Result<PgUrl, String> {
    let parsed = PgUrl::parse(url)
        .map_err(|_| format!("{key}: invalid PostgreSQL URL (credentials hidden)"))?;
    if !parsed.is_loopback() {
        return Err(format!(
            "{key}: --staff refuses non-loopback PostgreSQL host `{}` (loopback scratch only)",
            parsed.host()
        ));
    }
    if !parsed.is_scratch_database() {
        return Err(format!(
            "{key}: --staff refuses non-scratch database `{}` (use a scratch namespace such as vink_scratch_*)",
            parsed.database()
        ));
    }
    Ok(parsed)
}

/// Redacts cookies, session tokens, challenge handles, passwords, OTP codes and database URLs
/// from diagnostic logs.
pub fn redact_sensitive(input: &str) -> String {
    let mut text = input.to_string();
    // 1. Redact postgres/postgresql URLs carrying credentials or hosts.
    text = redact_prefix_tokens(&text, "postgres://", "<redacted-db-url>");
    text = redact_prefix_tokens(&text, "postgresql://", "<redacted-db-url>");
    // 2. Redact Vink opaque tokens and challenge handles.
    for prefix in ["vink_s1_", "vink_t1_", "vink_a1_", "vink_c1."] {
        text = redact_prefix_tokens(&text, prefix, "<redacted-token>");
    }
    // 3. Redact sensitive JSON string fields.
    for field in [
        "password",
        "current_password",
        "new_password",
        "confirm_password",
        "code",
        "credential",
        "challenge",
        "secret",
        "token",
    ] {
        text = redact_json_field(&text, field);
    }
    // 4. Redact sensitive HTTP/mail headers line by line.
    let mut lines = Vec::new();
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        let trimmed = lower.trim_start();
        if trimmed.starts_with("cookie:")
            || trimmed.starts_with("set-cookie:")
            || trimmed.starts_with("authorization:")
            || trimmed.starts_with("x-vink-code:")
        {
            if let Some((name, _)) = line.split_once(':') {
                lines.push(format!("{name}: <redacted>"));
            } else {
                lines.push("<redacted>".into());
            }
        } else {
            lines.push(line.to_string());
        }
    }
    let mut out = lines.join("\n");
    if input.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn redact_prefix_tokens(input: &str, prefix: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(prefix) {
        out.push_str(&rest[..pos]);
        out.push_str(replacement);
        let after = &rest[pos + prefix.len()..];
        let end = after
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '"' | '\'' | ';' | ',' | ')' | '}' | ']')
            })
            .unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn redact_json_field(input: &str, field: &str) -> String {
    let needle = format!("\"{field}\"");
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(&needle) {
        let after_key = &rest[pos + needle.len()..];
        let ws1 = after_key.trim_start();
        let Some(after_colon) = ws1.strip_prefix(':') else {
            out.push_str(&rest[..pos + needle.len()]);
            rest = after_key;
            continue;
        };
        let ws2 = after_colon.trim_start();
        let Some(after_quote) = ws2.strip_prefix('"') else {
            out.push_str(&rest[..pos + needle.len()]);
            rest = after_key;
            continue;
        };
        // Find the closing unescaped quote.
        let mut chars = after_quote.char_indices();
        let mut end = None;
        while let Some((idx, ch)) = chars.next() {
            if ch == '\\' {
                let _ = chars.next();
            } else if ch == '"' {
                end = Some(idx);
                break;
            }
        }
        let Some(end) = end else {
            out.push_str(&rest[..pos + needle.len()]);
            rest = after_key;
            continue;
        };
        out.push_str(&rest[..pos]);
        write!(out, "\"{field}\":\"<redacted>\"").unwrap();
        rest = &after_quote[end + 1..];
    }
    out.push_str(rest);
    out
}

const OTP_USAGE: &str = "usage: cargo xtask api-otp [--outbox DIR] (--handle HANDLE | --header-file PATH [--cookie-name NAME] | --latest) [--wait SECONDS] [--raw]";

#[derive(Debug, PartialEq, Eq)]
struct OutboxMessage {
    challenge_id: String,
    purpose: String,
    expires_at: String,
    code: String,
}

impl OutboxMessage {
    fn redacted_line(&self) -> String {
        format!(
            "challenge_id={} purpose={} expires_at={} otp=<redacted>",
            self.challenge_id, self.purpose, self.expires_at
        )
    }
}

pub fn run_otp(args: &[&str], env: &Env) -> Result<(), String> {
    let mut outbox: Option<PathBuf> = None;
    let mut handle: Option<String> = None;
    let mut header_file: Option<PathBuf> = None;
    let mut cookie_name: Option<String> = None;
    let mut latest = false;
    let mut wait_secs: u64 = 0;
    let mut raw = false;

    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--help" | "-h" => {
                println!("{OTP_USAGE}");
                return Ok(());
            }
            "--outbox" => {
                i += 1;
                let value = args
                    .get(i)
                    .filter(|v| !v.trim().is_empty())
                    .ok_or_else(|| format!("--outbox needs a directory; {OTP_USAGE}"))?;
                outbox = Some(PathBuf::from(value));
            }
            "--handle" => {
                i += 1;
                let value = args
                    .get(i)
                    .filter(|v| !v.trim().is_empty())
                    .ok_or_else(|| {
                        format!("--handle needs a challenge handle or id; {OTP_USAGE}")
                    })?;
                handle = Some((*value).to_string());
            }
            "--header-file" => {
                i += 1;
                let value = args
                    .get(i)
                    .filter(|v| !v.trim().is_empty())
                    .ok_or_else(|| format!("--header-file needs a path; {OTP_USAGE}"))?;
                header_file = Some(PathBuf::from(value));
            }
            "--cookie-name" => {
                i += 1;
                let value = args
                    .get(i)
                    .filter(|v| !v.trim().is_empty())
                    .ok_or_else(|| format!("--cookie-name needs a cookie name; {OTP_USAGE}"))?;
                cookie_name = Some((*value).to_string());
            }
            "--latest" => latest = true,
            "--wait" => {
                i += 1;
                let value = args
                    .get(i)
                    .and_then(|v| v.parse::<u64>().ok())
                    .filter(|secs| *secs <= 60)
                    .ok_or_else(|| format!("--wait expects 0..=60 seconds; {OTP_USAGE}"))?;
                wait_secs = value;
            }
            "--raw" => raw = true,
            other => return Err(format!("unsupported option `{other}`; {OTP_USAGE}")),
        }
        i += 1;
    }

    let selectors =
        usize::from(handle.is_some()) + usize::from(header_file.is_some()) + usize::from(latest);
    if selectors != 1 {
        return Err(format!(
            "choose exactly one of --handle, --header-file or --latest; {OTP_USAGE}"
        ));
    }
    if cookie_name.is_some() && header_file.is_none() {
        return Err(format!("--cookie-name requires --header-file; {OTP_USAGE}"));
    }

    let outbox_dir = outbox
        .or_else(|| env.get("VINK_IDENTITY_LOCAL_OUTBOX").map(PathBuf::from))
        .unwrap_or_else(|| root().join("target/identity/outbox"));
    let outbox_dir = if outbox_dir.is_relative() {
        root().join(outbox_dir)
    } else {
        outbox_dir
    };

    let challenge_id = if let Some(handle) = handle.as_deref() {
        Some(extract_challenge_id(handle)?)
    } else if let Some(path) = header_file.as_deref() {
        let headers = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read header file {}: {e}", path.display()))?;
        let cookie_val = extract_challenge_cookie(&headers, cookie_name.as_deref())?;
        Some(extract_challenge_id(&cookie_val)?)
    } else {
        None
    };

    let message = read_outbox_otp(
        &outbox_dir,
        challenge_id.as_deref(),
        Duration::from_secs(wait_secs),
    )?;
    if raw {
        println!("{}", message.code);
    } else {
        println!("{}", message.redacted_line());
    }
    Ok(())
}

fn extract_challenge_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let id = trimmed
        .strip_prefix("vink_c1.")
        .and_then(|rest| rest.split('.').next())
        .unwrap_or(trimmed);
    if id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        Ok(id.to_string())
    } else {
        Err("challenge handle or id has an invalid shape (value redacted)".into())
    }
}

fn extract_challenge_cookie(headers: &str, wanted: Option<&str>) -> Result<String, String> {
    const DEFAULTS: [&str; 3] = [
        "__Host-vink_staff_sign_in",
        "__Host-vink_register",
        "__Host-vink_sign_in",
    ];
    let names: Vec<&str> = match wanted {
        Some(name) => vec![name],
        None => DEFAULTS.to_vec(),
    };
    for line in headers.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if !key.eq_ignore_ascii_case("set-cookie") {
            continue;
        }
        let pair = value.trim().split(';').next().unwrap_or_default();
        let Some((name, cookie_value)) = pair.split_once('=') else {
            continue;
        };
        if names.contains(&name) && !cookie_value.is_empty() {
            return Ok(cookie_value.to_string());
        }
    }
    Err(format!(
        "no non-empty challenge Set-Cookie ({}) found in header file",
        names.join(", ")
    ))
}

fn read_outbox_otp(
    outbox: &Path,
    challenge_id: Option<&str>,
    wait: Duration,
) -> Result<OutboxMessage, String> {
    let meta = std::fs::symlink_metadata(outbox)
        .map_err(|_| format!("local outbox {} does not exist", outbox.display()))?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(format!(
            "local outbox {} must be a private directory (chmod 700)",
            outbox.display()
        ));
    }
    let deadline = Instant::now() + wait;
    let mut last_error: Option<String> = None;
    loop {
        let candidate = match challenge_id {
            Some(id) => {
                let path = outbox.join(format!("{id}.txt"));
                path.is_file().then(|| (id.to_string(), path))
            }
            None => latest_outbox_file(outbox)?,
        };
        if let Some((id, path)) = candidate {
            match std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read outbox entry {id}: {e}"))
                .and_then(|text| parse_outbox_message(&id, &text))
            {
                Ok(msg) => return Ok(msg),
                // LocalOutbox::deliver uses create_new() before write_all(), so retry empty/partial
                // reads until deadline instead of aborting --wait immediately.
                Err(err) => last_error = Some(err),
            }
        }
        if Instant::now() >= deadline {
            if let Some(err) = last_error {
                return Err(err);
            }
            return match challenge_id {
                Some(id) => Err(format!(
                    "no local outbox entry delivered for challenge {id} within {wait:?}"
                )),
                None => Err(format!(
                    "no local outbox entries found in {} within {wait:?}",
                    outbox.display()
                )),
            };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn latest_outbox_file(outbox: &Path) -> Result<Option<(String, PathBuf)>, String> {
    let mut best: Option<(std::time::SystemTime, String, PathBuf)> = None;
    for entry in std::fs::read_dir(outbox).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(stem) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".txt"))
        else {
            continue;
        };
        if extract_challenge_id(stem).is_err() {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(t, _, _)| modified > *t) {
            best = Some((modified, stem.to_string(), path));
        }
    }
    Ok(best.map(|(_, id, path)| (id, path)))
}

fn parse_outbox_message(challenge_id: &str, text: &str) -> Result<OutboxMessage, String> {
    let mut purpose = String::from("unknown");
    let mut expires_at = String::from("unknown");
    let mut code = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("X-Vink-Purpose: ") {
            purpose = value.trim().to_string();
        } else if let Some(value) = line.strip_prefix("X-Vink-Expires-At: ") {
            expires_at = value.trim().to_string();
        } else if let Some(value) = line.strip_prefix("X-Vink-Code: ") {
            let digits = value.trim();
            if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()) {
                code = Some(digits.to_string());
            }
        }
    }
    let code = code.ok_or_else(|| {
        format!("outbox entry {challenge_id} has no valid 6-digit X-Vink-Code header")
    })?;
    Ok(OutboxMessage {
        challenge_id: challenge_id.to_string(),
        purpose,
        expires_at,
        code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_and_live_scenarios_parse_and_reject_typos() {
        for domain in ApiDomain::ALL {
            assert_eq!(ApiDomain::parse(domain.name()), Ok(domain));
            assert!(!domain.contract_slices().is_empty());
            assert!(!domain.pg_slices().is_empty());
        }
        assert!(ApiDomain::parse("").is_err());
        assert!(ApiDomain::parse("unknown").is_err());

        for scenario in ApiLiveScenario::ALL {
            assert_eq!(ApiLiveScenario::parse(scenario.name()), Ok(scenario));
            assert!(!scenario.expand().is_empty());
        }
        assert_eq!(ApiLiveScenario::All.expand(), ApiLiveScenario::CONCRETE);
        assert!(ApiLiveScenario::parse("").is_err());
        assert!(ApiLiveScenario::parse("chrome").is_err());
    }

    #[test]
    fn web_contract_slices_cover_each_moved_test_once() {
        let wire = "contract::wire::tests::typed_call_uses_catalog_generated_operation_metadata";
        let refusal =
            "public_transport::tests::classifies_public_read_error_matrix_without_parsing_messages";
        for (domain, test) in [
            (ApiDomain::All, wire),
            (ApiDomain::All, refusal),
            (ApiDomain::Social, wire),
        ] {
            let selected = domain
                .contract_slices()
                .iter()
                .filter(|(owner, filter)| {
                    *owner == UnitOwner::Web && filter.is_none_or(|f| test.contains(f))
                })
                .count();
            assert_eq!(selected, 1, "{domain:?}: {test}");
        }
    }

    #[test]
    fn gateway_bot_requires_identity_in_the_live_plan() {
        let gateway = ApiVerifyScope::Live(ApiLiveScenario::NotificationsGateway);
        assert!(gateway.artifacts().contains(&Artifact::Identity));
        assert!(gateway.services().contains(&Service::Identity));
        assert!(gateway.migrations().contains(&"Identity scratch"));
    }

    #[test]
    fn plan_text_and_json_report_checks_prerequisites_cost_and_excluded_wasm_chrome() {
        let text = describe(ApiVerifyScope::Overview, None);
        for needle in [
            "NOT_RUN",
            "selected checks",
            "prerequisites:",
            "not selected:",
            "WASM build",
            "Chrome",
            "require_runnable",
            "verify static api",
            "staff-session",
        ] {
            assert!(text.contains(needle), "missing `{needle}`:\n{text}");
        }

        let value = describe_json(ApiVerifyScope::Live(ApiLiveScenario::StaffSession), None);
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["status"], "NOT_RUN");
        assert_eq!(value["mode"], "live");
        assert_eq!(value["prerequisites"]["tools"], json!(["rust", "psql"]));
        assert_eq!(
            value["prerequisites"]["artifacts"],
            json!(["app", "identity", "worker"])
        );
        assert_eq!(
            value["prerequisites"]["databases"],
            json!([TEST_DATABASE_URL])
        );
        assert_eq!(value["selected_checks"].as_array().unwrap().len(), 1);
        assert!(
            value["not_selected"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item.as_str().unwrap().contains("WASM"))
        );

        let contract_json = describe_json(ApiVerifyScope::Contract(ApiDomain::Staff), None);
        assert_eq!(contract_json["prerequisites"]["tools"], json!(["rust"]));
        assert_eq!(contract_json["prerequisites"]["databases"], json!([]));
        assert_eq!(contract_json["prerequisites"]["artifacts"], json!([]));
    }

    #[test]
    fn summary_distinguishes_pass_fail_not_run_and_unsupported() {
        let (text, code) = render_summary(
            "verify api contract",
            &[StepOutcome {
                id: "contract:app:http::auth::tests::".into(),
                status: StepStatus::Pass,
                detail: "0.40s".into(),
            }],
        );
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(text.contains("PASS") && text.contains("overall: PASS"));

        let (text, code) = render_summary(
            "verify api live",
            &[
                StepOutcome {
                    id: "live:staff-session".into(),
                    status: StepStatus::Fail,
                    detail: "Cookie: __Host-vink_staff_session=vink_t1_secret123".into(),
                },
                StepOutcome {
                    id: "live:password-cutover".into(),
                    status: StepStatus::NotRun,
                    detail: "skipped after earlier failure".into(),
                },
            ],
        );
        assert_eq!(code, ExitCode::FAILURE);
        assert!(text.contains("FAIL") && text.contains("NOT_RUN"));
        assert!(!text.contains("vink_t1_secret123"), "{text}");

        let (text, code) = render_summary(
            "verify api live",
            &[StepOutcome {
                id: "live:staff-session".into(),
                status: StepStatus::Unsupported,
                detail: "Unix sockets unavailable".into(),
            }],
        );
        assert_eq!(code, ExitCode::from(3));
        assert!(text.contains("UNSUPPORTED") && text.contains("PARTIAL"));
    }

    #[test]
    fn staff_origin_and_scratch_database_guards_fail_closed() {
        assert_eq!(
            validate_local_staff_origin("http://localhost:3000/", "http://127.0.0.1:3000").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            validate_local_staff_origin("http://staff.localhost", "http://127.0.0.1:3000").unwrap(),
            "http://staff.localhost"
        );
        assert_eq!(
            validate_local_staff_origin("http://[::1]:3000", "http://127.0.0.1:3000").unwrap(),
            "http://[::1]:3000"
        );

        for bad in [
            "https://admin.vink.forum",
            "http://admin.vink.forum",
            "http://192.168.1.20:3000",
            "http://0.0.0.0:3000",
            "http://127.0.0.1:3000", // same host as public_origin
            "http://127.0.0.1:4000", // same host as public_origin (port does not isolate cookies)
            "http://staff.localhost/api",
            "http://.localhost",
            "http://localhost.evil.test",
            "https://localhost:3000",
        ] {
            assert!(
                validate_local_staff_origin(bad, "http://127.0.0.1:3000").is_err(),
                "expected refusal for {bad}"
            );
        }

        assert!(
            validate_local_staff_origin("http://127.0.0.1:4000", "http://127.0.0.1:3000/").is_err(),
            "trailing slash on public_origin must not bypass same-host refusal"
        );
        assert!(
            validate_local_staff_origin("http://[0:0:0:0:0:0:0:1]:4000", "http://[::1]:3000")
                .is_err(),
            "non-canonical IPv6 form of same loopback address must fail closed"
        );
        assert!(
            validate_local_staff_origin("http://[::ffff:127.0.0.1]:4000", "http://127.0.0.1:3000")
                .is_err(),
            "IPv4-mapped IPv6 form of same loopback address must fail closed"
        );
        assert!(
            validate_local_staff_origin("http://localhost:+3000", "http://127.0.0.1:3000").is_err(),
            "signed +port must be rejected"
        );
        assert!(
            validate_local_staff_origin("http://localhost:3000", "not-an-origin").is_err(),
            "unparseable public_origin must fail closed"
        );

        let checks = planned_checks(ApiVerifyScope::Overview, None);
        let mut partial = vec![StepOutcome {
            id: "prerequisite:VINK_TEST_DATABASE_URL".into(),
            status: StepStatus::Fail,
            detail: "missing".into(),
        }];
        mark_remaining_not_run(&mut partial, &checks, "skipped");
        assert_eq!(partial.len(), checks.len() + 1);
        assert!(checks.iter().all(|c| {
            partial
                .iter()
                .any(|o| o.id == c.id && o.status == StepStatus::NotRun)
        }));

        assert!(
            validate_scratch_database_url(
                "DATABASE_URL",
                "postgres://vink_r:pw@127.0.0.1:5432/vink_scratch_app"
            )
            .is_ok()
        );
        for (bad_url, secret_marker) in [
            (
                "postgres://vink_r:supersecret-only@127.0.0.1:5432/vink",
                "supersecret-only",
            ),
            (
                "postgres://vink_r:supersecret-only@db.prod.internal:5432/vink_scratch_app",
                "supersecret-only",
            ),
            (
                "mysql://vink_r:supersecret-only@127.0.0.1:5432/vink_scratch_app",
                "supersecret-only",
            ),
        ] {
            let err = validate_scratch_database_url("DATABASE_URL", bad_url)
                .err()
                .unwrap();
            assert!(!err.contains(secret_marker), "error leaked secret: {err}");
        }
    }

    #[test]
    fn bot_lifecycle_requires_all_four_binaries_in_the_live_plan() {
        let bot = ApiVerifyScope::Live(ApiLiveScenario::BotLifecycle);
        assert_eq!(
            bot.artifacts(),
            vec![
                Artifact::App,
                Artifact::Identity,
                Artifact::Worker,
                Artifact::Notifications,
            ]
        );
        assert!(bot.services().contains(&Service::Identity));
        assert!(bot.services().contains(&Service::App));
        assert!(bot.services().contains(&Service::Worker));
        assert!(bot.services().contains(&Service::Notifications));
        assert!(bot.migrations().contains(&"Identity scratch"));
        assert!(bot.migrations().contains(&"App scratch"));
        assert!(bot.migrations().contains(&"Notifications scratch"));
    }

    #[test]
    fn redaction_strips_cookies_passwords_tokens_otps_and_db_urls() {
        let sample = "\
Set-Cookie: __Host-vink_staff_session=vink_t1_abcdef123456; Path=/; Secure; HttpOnly\n\
Cookie: __Host-vink_session=vink_s1_xyz789; __Host-vink_staff_sign_in=vink_c1.0123456789abcdef0123456789abcdef.topsecret\n\
Authorization: Bearer vink_s1_bearer999\n\
bot_token=vink_a1_botsecret123456\n\
X-Vink-Code: 482910\n\
body={\"username\":\"admin\",\"password\":\"mat-khau-bi-mat\",\"code\":\"482910\",\"credential\":\"vink_t1_raw\"}\n\
url=postgres://vink:db-pass-secret-only@127.0.0.1:5432/vink_scratch_app\n";
        let redacted = redact_sensitive(sample);
        for secret in [
            "vink_t1_abcdef123456",
            "vink_s1_xyz789",
            "vink_a1_botsecret123456",
            "vink_c1.0123456789abcdef0123456789abcdef.topsecret",
            "topsecret",
            "vink_s1_bearer999",
            "482910",
            "mat-khau-bi-mat",
            "vink_t1_raw",
            "db-pass-secret-only",
        ] {
            assert!(
                !redacted.contains(secret),
                "secret `{secret}` survived redaction:\n{redacted}"
            );
        }
        assert!(redacted.contains("Set-Cookie: <redacted>"));
        assert!(redacted.contains("Cookie: <redacted>"));
        assert!(redacted.contains("Authorization: <redacted>"));
        assert!(redacted.contains("X-Vink-Code: <redacted>"));
        assert!(redacted.contains("\"password\":\"<redacted>\""));
        assert!(redacted.contains("\"code\":\"<redacted>\""));
        assert!(redacted.contains("<redacted-db-url>"));
    }

    #[test]
    fn local_outbox_helper_reads_by_handle_header_or_latest_and_redacts_default_output() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("vink-otp-test-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();

        let id = "019a9b10000170008000000000000042";
        let secret_handle = format!("vink_c1.{id}.very-secret-token");
        std::fs::write(
            dir.join(format!("{id}.txt")),
            "To: admin@example.invalid\nSubject: Mã đăng nhập Vink Admin\nX-Vink-Purpose: staff_sign_in\nX-Vink-Expires-At: 2026-12-03T10:10:00Z\nX-Vink-Code: 739104\n\nMã của bạn là 739104.\n",
        )
        .unwrap();

        // 1. Handle extraction & redacted log line never expose secret handle or OTP.
        let extracted = extract_challenge_id(&secret_handle).unwrap();
        assert_eq!(extracted, id);
        let msg = read_outbox_otp(&dir, Some(&extracted), Duration::ZERO).unwrap();
        assert_eq!(msg.code, "739104");
        assert_eq!(msg.purpose, "staff_sign_in");
        let redacted = msg.redacted_line();
        assert!(redacted.contains("otp=<redacted>") && !redacted.contains("739104"));
        assert!(!redacted.contains("very-secret-token"));

        // 2. Header file extraction picks Set-Cookie without echoing it.
        let headers = format!(
            "HTTP/1.1 202 Accepted\r\nSet-Cookie: __Host-vink_staff_sign_in={secret_handle}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=600\r\n\r\n"
        );
        let cookie = extract_challenge_cookie(&headers, None).unwrap();
        assert_eq!(extract_challenge_id(&cookie).unwrap(), id);

        // 3. Latest lookup works.
        let latest = read_outbox_otp(&dir, None, Duration::ZERO).unwrap();
        assert_eq!(latest.challenge_id, id);

        // 4. Path traversal and invalid handle shapes fail closed without echoing input.
        let bad = extract_challenge_id("../etc/passwd-secret").unwrap_err();
        assert!(!bad.contains("passwd-secret"));

        // 5. World-readable outbox directory is refused.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(read_outbox_otp(&dir, Some(id), Duration::ZERO).is_err());

        // 6. --wait retries transient empty/partial file creation before failing.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let race_id = "019a9b10000170008000000000000043";
        let race_path = dir.join(format!("{race_id}.txt"));
        std::fs::write(&race_path, "").unwrap();
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            std::fs::write(
                &race_path,
                "X-Vink-Purpose: registration\nX-Vink-Expires-At: 2026-12-03T10:10:00Z\nX-Vink-Code: 654321\n\n654321\n",
            )
            .unwrap();
        });
        let delayed = read_outbox_otp(&dir, Some(race_id), Duration::from_secs(2)).unwrap();
        writer.join().unwrap();
        assert_eq!(delayed.code, "654321");

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
