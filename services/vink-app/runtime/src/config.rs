//! Process configuration read from the environment. [`Config`] serves `vink-app serve|dev-seed`
//! and `vink-worker` with the runtime credential; [`MigrateConfig`] serves `vink-app migrate`
//! with the separate migration credential.
//!
//! Validation collects every problem at once and never echoes a database URL.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

use vink_app_core::domain::abuse::TrustedProxies;
use vink_app_core::domain::ids::PrincipalId;
use vink_app_core::domain::work_view::ViewDigestKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Developer machine. Allows the loopback-only identity fixture and the development seed.
    Local,
    /// Default. Private routes stay closed until an auth authority is selected (D-05).
    Production,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Text,
    Json,
}

#[derive(Clone)]
pub struct Config {
    pub profile: Profile,
    pub database_url: String,
    pub bind: SocketAddr,
    /// Origin the browser uses, e.g. `http://127.0.0.1:3000`; canonical URLs and the
    /// Origin check for unsafe API methods use it.
    pub public_origin: String,
    /// Directory containing `pkg/` (wasm, JS and CSS built by `cargo xtask build`).
    pub site_root: PathBuf,
    /// Local-profile identity fixture; see `vink_app::identity`.
    pub dev_principal: Option<PrincipalId>,
    /// The separate Identity process, when configured; see `vink_app::identity::IdentityService`.
    pub identity: Option<IdentitySettings>,
    /// `VINK_AUTH_SIGN_IN`: whether the sign-in routes may start new sessions. Default `enabled`
    /// in the local profile and `disabled` in production, where D-05 is Provisional: production
    /// activation is an explicit operator decision, not a side effect of configuring Identity.
    /// Sessions already issued keep being verified either way.
    pub sign_in_enabled: bool,
    /// `VINK_AUTH_GOOGLE`: whether Google OIDC sign-in routes are open. Default `disabled` in
    /// every profile; requires `VINK_AUTH_SIGN_IN=enabled` and `VINK_IDENTITY_SOCKET`.
    pub auth_google_enabled: bool,
    /// Allows setup only. Identity always enforces enrolled accounts.
    pub auth_two_factor: bool,
    /// `VINK_AUTOMATION`: whether bot tokens are accepted (#1280). Default `disabled` in every
    /// profile; requires `VINK_IDENTITY_SOCKET`. No environment enables it before #1297.
    pub automation_enabled: bool,
    /// Kill switch for the personalized Explore mode and its private reads.
    pub following_feed_enabled: bool,
    /// Shows the unapproved drafts of `/privacy` and `/terms` (#1238). Visible unless explicitly disabled.
    pub legal_draft: bool,
    pub reputation_reads: bool,
    /// `VINK_TRUSTED_PROXIES`: proxies whose `X-Forwarded-For` attributes a request to a client
    /// network for rate limits. Empty: only the TCP peer counts.
    pub trusted_proxies: TrustedProxies,
    /// `VINK_WORK_VIEW_DIGEST_KEY`: 32-byte (64-hex) HMAC key for reader view-dedupe digests.
    /// `VINK_PROFILE=local` falls back to a fixed development key; production leaves `None` unless
    /// configured so missing secrets fail closed on view intake.
    pub work_view_digest_key: Option<ViewDigestKey>,
    /// `VINK_STAFF_ORIGIN` (#744): the platform-administration entrance. `None` (the default)
    /// mounts no Staff route; see [`StaffSettings`].
    pub staff: Option<StaffSettings>,
    /// The Staff analytics read (#1029).
    pub staff_analytics: StaffAnalyticsSettings,
    /// `VINK_MEDIA_ROOT` (WR-08): private directory for authorized reads of draft, review
    /// and currently published images. `None` (the default) keeps image routes at `404`.
    pub media_root: Option<PathBuf>,
    /// `VINK_MEDIA_UPLOADS` (#1215): take new images as well. Off by default; needs `media_root`.
    pub media_uploads: bool,
    pub log_format: LogFormat,
}

/// `VINK_STAFF_ANALYTICS` and `VINK_STAFF_ANALYTICS_TRAFFIC_URL` (#1029, Epic #971 Q09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaffAnalyticsSettings {
    /// `enabled` (default) serves the overview's numbers; `disabled` publishes every number as
    /// `disabled` without reading the database (the stop for old or wrong numbers).
    pub serving: bool,
    /// The external traffic dashboard the page links to: an `https` URL without credentials,
    /// at most [`MAX_TRAFFIC_URL`] bytes. The server never requests it and holds no token for it.
    pub traffic_url: Option<String>,
}

/// The longest traffic dashboard URL accepted.
pub const MAX_TRAFFIC_URL: usize = 512;

/// The Staff entrance (#744). Present only when `VINK_STAFF_ORIGIN` names an origin on another
/// host than `VINK_PUBLIC_ORIGIN` and the Identity process is configured. It grants nothing: each
/// request still needs a Staff-purpose session and a current admin seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaffSettings {
    /// The only `Origin` Staff routes accept; the Staff cookie is host-only on it.
    pub origin: String,
    /// `VINK_STAFF_SIGN_IN`: whether new Staff sessions may start. Default `enabled` in the local
    /// profile and `disabled` in production, where origin, MFA/step-up, TTL, bootstrap and edge
    /// controls still await the owner's decision (#747 Q14). Existing Staff sessions are verified
    /// and can log out either way.
    pub sign_in_enabled: bool,
}

impl Config {
    /// A scratch name, loopback transport, explicit local opt-in and session-based identity.
    /// A client cannot select this lane. The database additionally requires a revision grant.
    pub fn taxonomy_playground(&self, enabled: Option<&str>) -> bool {
        let Ok(options) = self
            .database_url
            .parse::<sqlx::postgres::PgConnectOptions>()
        else {
            return false;
        };
        self.profile == Profile::Local
            && enabled == Some("enabled")
            && self.bind.ip().is_loopback()
            && self.dev_principal.is_none()
            && matches!(options.get_host(), "127.0.0.1" | "::1" | "localhost")
            && options
                .get_database()
                .is_some_and(|name| name.starts_with("vink_taxonomy_scratch"))
    }
}

/// Loopback/local development key only. Never used in [`Profile::Production`].
const LOCAL_WORK_VIEW_DIGEST_KEY: ViewDigestKey = ViewDigestKey::from_bytes([0x56; 32]);

/// Wire codec selected for private Unix-socket RPC calls (`protobuf` default, `json` rollback).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RpcCodec {
    #[default]
    Protobuf,
    Json,
}

impl RpcCodec {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Protobuf => "protobuf",
            Self::Json => "json",
        }
    }
}

pub fn parse_rpc_codec(var: &str, raw: Option<&str>) -> Result<RpcCodec, String> {
    match raw.map(str::trim).filter(|v| !v.is_empty()) {
        None | Some("protobuf") => Ok(RpcCodec::Protobuf),
        Some("json") => Ok(RpcCodec::Json),
        Some(other) => Err(format!(
            "{var}: expected `protobuf` or `json`, got `{other}`"
        )),
    }
}

/// Where the Identity process listens and which OS user must be serving that socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentitySettings {
    pub socket: PathBuf,
    pub server_uid: u32,
    pub codec: RpcCodec,
}

/// `sun_path` is 104 bytes on macOS and 108 on Linux, including the terminator.
pub const MAX_SOCKET_PATH: usize = 100;

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("profile", &self.profile)
            .field("database_url", &"<redacted>")
            .field("bind", &self.bind)
            .field("public_origin", &self.public_origin)
            .field("site_root", &self.site_root)
            .field("dev_principal", &self.dev_principal)
            .field("identity", &self.identity)
            .field("sign_in_enabled", &self.sign_in_enabled)
            .field("auth_google_enabled", &self.auth_google_enabled)
            .field("automation_enabled", &self.automation_enabled)
            .field("following_feed_enabled", &self.following_feed_enabled)
            .field("legal_draft", &self.legal_draft)
            .field("reputation_reads", &self.reputation_reads)
            .field("trusted_proxies", &self.trusted_proxies)
            .field(
                "work_view_digest_key",
                &self.work_view_digest_key.as_ref().map(|_| "<redacted>"),
            )
            .field("staff", &self.staff)
            .field("staff_analytics", &self.staff_analytics)
            .field("media_reads_enabled", &self.media_root.is_some())
            .field("media_uploads_enabled", &self.media_uploads)
            .field("log_format", &self.log_format)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub problems: Vec<String>,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "invalid configuration:")?;
        for problem in &self.problems {
            writeln!(f, "  - {problem}")?;
        }
        write!(f, "see .env.example and docs/engineering/README.md")
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();
        let value = |key: &str| get(key).filter(|v| !v.trim().is_empty());

        let profile = match value("VINK_PROFILE").as_deref() {
            None | Some("production") => Profile::Production,
            Some("local") => Profile::Local,
            Some(other) => {
                problems.push(format!(
                    "VINK_PROFILE: expected `local` or `production`, got `{other}`"
                ));
                Profile::Production
            }
        };

        let database_url = database_url(
            "DATABASE_URL",
            value("DATABASE_URL"),
            "PostgreSQL URL of the runtime role",
            &mut problems,
        );

        let bind = match value("VINK_BIND")
            .unwrap_or_else(|| "127.0.0.1:3000".into())
            .parse()
        {
            Ok(addr) => addr,
            Err(_) => {
                problems.push("VINK_BIND: expected host:port such as 127.0.0.1:3000".into());
                SocketAddr::from(([127, 0, 0, 1], 3000))
            }
        };

        let public_origin = match value("VINK_PUBLIC_ORIGIN") {
            Some(origin) => match normalize_origin(&origin) {
                Some(origin) => origin,
                None => {
                    problems.push(
                        "VINK_PUBLIC_ORIGIN: expected scheme://host[:port] without a path".into(),
                    );
                    String::new()
                }
            },
            None if profile == Profile::Local => format!("http://{bind}"),
            None => {
                problems.push("VINK_PUBLIC_ORIGIN: required in the production profile".into());
                String::new()
            }
        };

        let site_root =
            PathBuf::from(value("VINK_SITE_ROOT").unwrap_or_else(|| "target/site".into()));

        let dev_principal = match value("VINK_DEV_PRINCIPAL") {
            None => None,
            Some(raw) => {
                if profile != Profile::Local {
                    problems.push(
                        "VINK_DEV_PRINCIPAL: identity fixture is only allowed with VINK_PROFILE=local"
                            .into(),
                    );
                }
                if !bind.ip().is_loopback() {
                    problems.push(
                        "VINK_DEV_PRINCIPAL: identity fixture requires a loopback VINK_BIND".into(),
                    );
                }
                match PrincipalId::parse(&raw) {
                    Some(id) => Some(id),
                    None => {
                        problems.push("VINK_DEV_PRINCIPAL: expected a UUID".into());
                        None
                    }
                }
            }
        };

        let identity_codec = match parse_rpc_codec(
            "VINK_IDENTITY_RPC_CODEC",
            value("VINK_IDENTITY_RPC_CODEC").as_deref(),
        ) {
            Ok(codec) => codec,
            Err(problem) => {
                problems.push(problem);
                RpcCodec::Protobuf
            }
        };

        let identity = match (
            value("VINK_IDENTITY_SOCKET"),
            value("VINK_IDENTITY_SERVER_UID"),
        ) {
            (None, None) => None,
            (Some(_), None) => {
                problems.push(
                    "VINK_IDENTITY_SERVER_UID: required with VINK_IDENTITY_SOCKET (user id that must serve the socket)"
                        .into(),
                );
                None
            }
            (None, Some(_)) => {
                problems.push("VINK_IDENTITY_SERVER_UID: set without VINK_IDENTITY_SOCKET".into());
                None
            }
            (Some(socket), Some(uid)) => {
                if socket.len() > MAX_SOCKET_PATH {
                    problems.push(format!(
                        "VINK_IDENTITY_SOCKET: longer than {MAX_SOCKET_PATH} bytes, the Unix socket path limit"
                    ));
                }
                match uid.trim().parse::<u32>() {
                    Ok(server_uid) => Some(IdentitySettings {
                        socket: PathBuf::from(socket),
                        server_uid,
                        codec: identity_codec,
                    }),
                    Err(_) => {
                        problems
                            .push("VINK_IDENTITY_SERVER_UID: expected a numeric user id".into());
                        None
                    }
                }
            }
        };

        let sign_in_enabled = match value("VINK_AUTH_SIGN_IN").as_deref().map(str::trim) {
            None => profile == Profile::Local,
            Some("enabled") => true,
            Some("disabled") => false,
            Some(other) => {
                problems.push(format!(
                    "VINK_AUTH_SIGN_IN: expected `enabled` or `disabled`, got `{other}`"
                ));
                false
            }
        };
        let auth_two_factor = match value("VINK_AUTH_TWO_FACTOR").as_deref().map(str::trim) {
            None | Some("disabled") => false,
            Some("enabled") => true,
            Some(_) => {
                problems.push("VINK_AUTH_TWO_FACTOR: expected enabled or disabled".into());
                false
            }
        };
        let auth_google_enabled = match value("VINK_AUTH_GOOGLE").as_deref().map(str::trim) {
            None | Some("disabled") => false,
            Some("enabled") => true,
            Some(other) => {
                problems.push(format!(
                    "VINK_AUTH_GOOGLE: expected `enabled` or `disabled`, got `{other}`"
                ));
                false
            }
        };
        let automation_enabled = match value("VINK_AUTOMATION").as_deref().map(str::trim) {
            None | Some("disabled") => false,
            Some("enabled") => true,
            Some(_) => {
                problems.push("VINK_AUTOMATION: expected `enabled` or `disabled`".into());
                false
            }
        };
        if automation_enabled && identity.is_none() {
            problems.push(
                "VINK_AUTOMATION: `enabled` needs VINK_IDENTITY_SOCKET (the Identity process)"
                    .into(),
            );
        }
        let reputation_reads = match value("VINK_REPUTATION_READS").as_deref() {
            None | Some("disabled") => false,
            Some("enabled") => true,
            Some(_) => {
                problems.push("VINK_REPUTATION_READS: expected enabled or disabled".into());
                false
            }
        };
        let following_feed_enabled = match value("VINK_FOLLOWING_FEED").as_deref().map(str::trim) {
            None | Some("enabled") => true,
            Some("disabled") => false,
            Some(_) => {
                problems.push("VINK_FOLLOWING_FEED: expected `enabled` or `disabled`".into());
                false
            }
        };
        let legal_draft = match value("VINK_LEGAL_DRAFT").as_deref().map(str::trim) {
            None | Some("enabled") => true,
            Some("disabled") => false,
            Some(_) => {
                problems.push("VINK_LEGAL_DRAFT: expected `enabled` or `disabled`".into());
                false
            }
        };
        let media_root = value("VINK_MEDIA_ROOT").map(PathBuf::from);
        let media_uploads = match value("VINK_MEDIA_UPLOADS").as_deref().map(str::trim) {
            None | Some("disabled") => false,
            Some("enabled") => true,
            Some(_) => {
                problems.push("VINK_MEDIA_UPLOADS: expected `enabled` or `disabled`".into());
                false
            }
        };
        if media_root
            .as_ref()
            .map_or(media_uploads, |root| !root.is_absolute())
        {
            problems.push(
                "VINK_MEDIA_ROOT: expected an absolute directory outside VINK_SITE_ROOT; `VINK_MEDIA_UPLOADS=enabled` needs one"
                    .into(),
            );
        }
        if sign_in_enabled && identity.is_none() && value("VINK_AUTH_SIGN_IN").is_some() {
            problems.push(
                "VINK_AUTH_SIGN_IN: `enabled` needs VINK_IDENTITY_SOCKET (the Identity process)"
                    .into(),
            );
        }
        if auth_google_enabled && (!sign_in_enabled || identity.is_none()) {
            problems.push(
                "VINK_AUTH_GOOGLE: `enabled` needs VINK_AUTH_SIGN_IN=enabled and VINK_IDENTITY_SOCKET"
                    .into(),
            );
        }
        let trusted_proxies = match value("VINK_TRUSTED_PROXIES") {
            None => TrustedProxies::default(),
            Some(raw) => TrustedProxies::parse(&raw).unwrap_or_else(|entry| {
                problems.push(format!(
                    "VINK_TRUSTED_PROXIES: `{entry}` is not an IP address or CIDR range"
                ));
                TrustedProxies::default()
            }),
        };

        let work_view_digest_key = match value("VINK_WORK_VIEW_DIGEST_KEY") {
            Some(raw) => match ViewDigestKey::parse_hex(&raw) {
                Some(key) => Some(key),
                None => {
                    problems.push(
                        "VINK_WORK_VIEW_DIGEST_KEY: expected 64 hexadecimal digits (32 bytes)"
                            .into(),
                    );
                    None
                }
            },
            None if profile == Profile::Local => Some(LOCAL_WORK_VIEW_DIGEST_KEY),
            None => None,
        };

        let staff = staff_settings(
            value("VINK_STAFF_ORIGIN"),
            value("VINK_STAFF_SIGN_IN"),
            StaffContext {
                profile,
                public_origin: &public_origin,
                identity: identity.is_some(),
                dev_fixture: dev_principal.is_some(),
            },
            &mut problems,
        );

        let staff_analytics = staff_analytics_settings(
            value("VINK_STAFF_ANALYTICS"),
            value("VINK_STAFF_ANALYTICS_TRAFFIC_URL"),
            &mut problems,
        );

        let log_format = log_format(value("VINK_LOG_FORMAT"), &mut problems);

        if problems.is_empty() {
            Ok(Self {
                profile,
                database_url,
                bind,
                public_origin,
                site_root,
                dev_principal,
                identity,
                sign_in_enabled,
                auth_google_enabled,
                auth_two_factor,
                automation_enabled,
                following_feed_enabled,
                legal_draft,
                reputation_reads,
                trusted_proxies,
                work_view_digest_key,
                staff,
                staff_analytics,
                media_root,
                media_uploads,
                log_format,
            })
        } else {
            Err(ConfigError { problems })
        }
    }
}

/// Configuration of `vink-app migrate`. It reads only `VINK_MIGRATE_DATABASE_URL`, never
/// `DATABASE_URL`: the runtime role gets no DDL rights by accident, and a missing migration
/// credential stops the command instead of falling back to another role.
#[derive(Clone)]
pub struct MigrateConfig {
    pub database_url: String,
    pub log_format: LogFormat,
}

impl fmt::Debug for MigrateConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MigrateConfig")
            .field("database_url", &"<redacted>")
            .field("log_format", &self.log_format)
            .finish()
    }
}

impl MigrateConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();
        let value = |key: &str| get(key).filter(|v| !v.trim().is_empty());
        let database_url = database_url(
            "VINK_MIGRATE_DATABASE_URL",
            value("VINK_MIGRATE_DATABASE_URL"),
            "PostgreSQL URL of the migration role, separate from DATABASE_URL",
            &mut problems,
        );
        let log_format = log_format(value("VINK_LOG_FORMAT"), &mut problems);
        if problems.is_empty() {
            Ok(Self {
                database_url,
                log_format,
            })
        } else {
            Err(ConfigError { problems })
        }
    }
}

fn database_url(
    key: &str,
    raw: Option<String>,
    purpose: &str,
    problems: &mut Vec<String>,
) -> String {
    match raw {
        Some(url) if url.starts_with("postgres://") || url.starts_with("postgresql://") => url,
        Some(_) => {
            problems.push(format!("{key}: must be a postgres:// or postgresql:// URL"));
            String::new()
        }
        None => {
            problems.push(format!("{key}: missing ({purpose})"));
            String::new()
        }
    }
}

fn staff_analytics_settings(
    serving: Option<String>,
    traffic_url: Option<String>,
    problems: &mut Vec<String>,
) -> StaffAnalyticsSettings {
    let serving = match serving.as_deref().map(str::trim) {
        None | Some("enabled") => true,
        Some("disabled") => false,
        Some(other) => {
            problems.push(format!(
                "VINK_STAFF_ANALYTICS: expected `enabled` or `disabled`, got `{other}`"
            ));
            true
        }
    };
    let traffic_url = traffic_url
        .map(|raw| raw.trim().to_owned())
        .filter(|raw| !raw.is_empty())
        .and_then(|raw| match traffic_url_problem(&raw) {
            None => Some(raw),
            Some(problem) => {
                problems.push(format!("VINK_STAFF_ANALYTICS_TRAFFIC_URL: {problem}"));
                None
            }
        });
    StaffAnalyticsSettings {
        serving,
        traffic_url,
    }
}

/// Why `raw` is not an acceptable traffic dashboard link. The value is never echoed: a URL can
/// carry a secret.
fn traffic_url_problem(raw: &str) -> Option<&'static str> {
    if raw.len() > MAX_TRAFFIC_URL {
        return Some("longer than 512 bytes");
    }
    let Ok(uri) = raw.parse::<hyper::Uri>() else {
        return Some("not a URL");
    };
    if uri.scheme_str() != Some("https") {
        return Some("expected an https URL");
    }
    match uri.authority() {
        None => Some("expected a host"),
        Some(authority) if authority.as_str().contains('@') => {
            Some("credentials are not allowed in the URL")
        }
        Some(authority) if authority.host().is_empty() => Some("expected a host"),
        Some(_) => None,
    }
}

fn log_format(raw: Option<String>, problems: &mut Vec<String>) -> LogFormat {
    match raw.as_deref() {
        None | Some("text") => LogFormat::Text,
        Some("json") => LogFormat::Json,
        Some(other) => {
            problems.push(format!(
                "VINK_LOG_FORMAT: expected `text` or `json`, got `{other}`"
            ));
            LogFormat::Text
        }
    }
}

struct StaffContext<'a> {
    profile: Profile,
    public_origin: &'a str,
    identity: bool,
    dev_fixture: bool,
}

/// `VINK_STAFF_ORIGIN` / `VINK_STAFF_SIGN_IN` (#744). Closed unless an origin is named.
fn staff_settings(
    origin: Option<String>,
    sign_in: Option<String>,
    context: StaffContext<'_>,
    problems: &mut Vec<String>,
) -> Option<StaffSettings> {
    let Some(raw) = origin else {
        if sign_in.is_some() {
            problems.push("VINK_STAFF_SIGN_IN: set without VINK_STAFF_ORIGIN".into());
        }
        return None;
    };
    let Some(origin) = normalize_origin(&raw) else {
        problems.push("VINK_STAFF_ORIGIN: expected scheme://host[:port] without a path".into());
        return None;
    };
    if origin_host(&origin) == origin_host(context.public_origin) {
        problems.push(
            "VINK_STAFF_ORIGIN: must use another host than VINK_PUBLIC_ORIGIN (cookies are not isolated by port)"
                .into(),
        );
    }
    if !context.identity {
        problems.push(
            "VINK_STAFF_ORIGIN: needs VINK_IDENTITY_SOCKET (Staff sessions are issued by Identity)"
                .into(),
        );
    }
    if context.dev_fixture {
        problems.push(
            "VINK_STAFF_ORIGIN: cannot be combined with VINK_DEV_PRINCIPAL (the local fixture authenticates no Staff session)"
                .into(),
        );
    }
    let sign_in_enabled = match sign_in.as_deref().map(str::trim) {
        None => context.profile == Profile::Local,
        Some("enabled") => true,
        Some("disabled") => false,
        Some(other) => {
            problems.push(format!(
                "VINK_STAFF_SIGN_IN: expected `enabled` or `disabled`, got `{other}`"
            ));
            false
        }
    };
    Some(StaffSettings {
        origin,
        sign_in_enabled,
    })
}

/// The host of a normalized origin, without scheme or port (cookie scope ignores both).
fn origin_host(origin: &str) -> &str {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
        .unwrap_or(origin);
    match rest.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(v6),
        None => rest.rsplit_once(':').map_or(rest, |(host, _)| host),
    }
}

fn normalize_origin(raw: &str) -> Option<String> {
    let origin = raw.trim_end_matches('/');
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))?;
    (!rest.is_empty() && !rest.contains(['/', '?', '#', ' '])).then(|| origin.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn load(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let env: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|key| env.get(key).cloned())
    }

    const URL: &str = "postgres://vink:secret@127.0.0.1:5432/vink";
    const DEV: &str = "11111111-1111-4111-8111-111111111111";

    #[test]
    fn taxonomy_simulation_requires_explicit_local_scratch_and_session_identity() {
        let mut config = load(&[
            ("VINK_PROFILE", "local"),
            (
                "DATABASE_URL",
                "postgres://localhost/vink_taxonomy_scratch_test",
            ),
        ])
        .unwrap();
        assert!(config.taxonomy_playground(Some("enabled")));
        assert!(!config.taxonomy_playground(None));
        config.profile = Profile::Production;
        assert!(!config.taxonomy_playground(Some("enabled")));
        config.profile = Profile::Local;
        config.dev_principal = PrincipalId::parse(DEV);
        assert!(!config.taxonomy_playground(Some("enabled")));
        config.dev_principal = None;
        config.database_url = URL.into();
        assert!(!config.taxonomy_playground(Some("enabled")));
    }

    #[test]
    fn staff_analytics_serves_by_default_and_links_only_a_plain_https_url() {
        let base = [
            ("DATABASE_URL", URL),
            ("VINK_PUBLIC_ORIGIN", "https://vink.example"),
        ];
        let config = load(&base).unwrap();
        assert_eq!(
            config.staff_analytics,
            StaffAnalyticsSettings {
                serving: true,
                traffic_url: None
            }
        );
        let with = |pairs: &[(&'static str, &'static str)]| {
            let mut all = base.to_vec();
            all.extend_from_slice(pairs);
            load(&all)
        };
        let config = with(&[
            ("VINK_STAFF_ANALYTICS", "disabled"),
            (
                "VINK_STAFF_ANALYTICS_TRAFFIC_URL",
                " https://stats.example/vink?range=30d ",
            ),
        ])
        .unwrap();
        assert!(!config.staff_analytics.serving);
        assert_eq!(
            config.staff_analytics.traffic_url.as_deref(),
            Some("https://stats.example/vink?range=30d")
        );
        let blank = with(&[("VINK_STAFF_ANALYTICS_TRAFFIC_URL", " ")]).unwrap();
        assert_eq!(blank.staff_analytics.traffic_url, None);
        let long = format!("https://stats.example/{}", "a".repeat(MAX_TRAFFIC_URL));
        let long: &'static str = Box::leak(long.into_boxed_str());
        for (raw, problem) in [
            ("http://stats.example/vink", "expected an https URL"),
            ("https://user:TOKEN_CANARY@stats.example/", "credentials"),
            ("/relative/path", "expected an https URL"),
            ("not a url at all", "not a URL"),
            (long, "longer than 512 bytes"),
        ] {
            let error = with(&[("VINK_STAFF_ANALYTICS_TRAFFIC_URL", raw)]).unwrap_err();
            let text = error.to_string();
            assert!(text.contains(problem), "{raw}: {text}");
            assert!(!text.contains("TOKEN_CANARY"), "{text}");
        }
        let error = with(&[("VINK_STAFF_ANALYTICS", "maybe")]).unwrap_err();
        assert!(error.to_string().contains("VINK_STAFF_ANALYTICS: expected"));
    }

    #[test]
    fn missing_settings_are_all_reported_without_secrets() {
        let error = load(&[]).unwrap_err();
        let text = error.to_string();
        assert!(text.contains("DATABASE_URL: missing"), "{text}");
        assert!(text.contains("VINK_PUBLIC_ORIGIN: required"), "{text}");

        let error = load(&[("DATABASE_URL", "mysql://vink:secret@db/vink")]).unwrap_err();
        assert!(!error.to_string().contains("secret"));
    }

    #[test]
    fn production_is_the_default_and_rejects_the_identity_fixture() {
        let error = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PUBLIC_ORIGIN", "https://vink.example"),
            ("VINK_DEV_PRINCIPAL", DEV),
        ])
        .unwrap_err();
        assert_eq!(error.problems.len(), 1, "{error}");
        assert!(error.problems[0].contains("only allowed with VINK_PROFILE=local"));
    }

    #[test]
    fn identity_fixture_requires_loopback_bind() {
        let error = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PROFILE", "local"),
            ("VINK_BIND", "0.0.0.0:3000"),
            ("VINK_DEV_PRINCIPAL", DEV),
        ])
        .unwrap_err();
        assert!(error.to_string().contains("requires a loopback VINK_BIND"));
    }

    #[test]
    fn local_profile_defaults() {
        let config = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PROFILE", "local"),
            ("VINK_DEV_PRINCIPAL", DEV),
        ])
        .unwrap();
        assert_eq!(config.profile, Profile::Local);
        assert_eq!(config.public_origin, "http://127.0.0.1:3000");
        assert_eq!(config.dev_principal, PrincipalId::parse(DEV));
        assert!(!format!("{config:?}").contains("secret"));
    }

    #[test]
    fn identity_socket_needs_the_server_uid() {
        let base = [("DATABASE_URL", URL), ("VINK_PROFILE", "local")];
        let with = |extra: &[(&str, &str)]| {
            let pairs: Vec<(&str, &str)> = base.iter().chain(extra).copied().collect();
            load(&pairs)
        };
        assert_eq!(with(&[]).unwrap().identity, None);
        let error = with(&[("VINK_IDENTITY_SOCKET", "/run/vink/identity.sock")]).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("VINK_IDENTITY_SERVER_UID: required"),
            "{error}"
        );
        let error = with(&[("VINK_IDENTITY_SERVER_UID", "1000")]).unwrap_err();
        assert!(
            error.to_string().contains("without VINK_IDENTITY_SOCKET"),
            "{error}"
        );
        let config = with(&[
            ("VINK_IDENTITY_SOCKET", "/run/vink/identity.sock"),
            ("VINK_IDENTITY_SERVER_UID", "1000"),
        ])
        .unwrap();
        assert_eq!(
            config.identity,
            Some(IdentitySettings {
                socket: PathBuf::from("/run/vink/identity.sock"),
                server_uid: 1000,
                codec: RpcCodec::Protobuf,
            })
        );
        let rollback = with(&[
            ("VINK_IDENTITY_SOCKET", "/run/vink/identity.sock"),
            ("VINK_IDENTITY_SERVER_UID", "1000"),
            ("VINK_IDENTITY_RPC_CODEC", "json"),
        ])
        .unwrap();
        assert_eq!(rollback.identity.unwrap().codec, RpcCodec::Json);
        assert!(
            with(&[("VINK_IDENTITY_RPC_CODEC", "xml")])
                .unwrap_err()
                .to_string()
                .contains("VINK_IDENTITY_RPC_CODEC")
        );
    }

    /// Production activation of sign-in is explicit (D-05 Provisional); local development keeps
    /// it on. Trusted proxies are validated entry by entry.
    #[test]
    fn sign_in_activation_is_explicit_in_production_and_proxies_are_validated() {
        let identity = [
            ("VINK_IDENTITY_SOCKET", "/run/vink/identity.sock"),
            ("VINK_IDENTITY_SERVER_UID", "1000"),
        ];
        let with = |extra: &[(&str, &str)]| {
            let mut pairs = vec![
                ("DATABASE_URL", URL),
                ("VINK_PUBLIC_ORIGIN", "https://vink.example"),
            ];
            pairs.extend_from_slice(&identity);
            pairs.extend_from_slice(extra);
            load(&pairs)
        };
        let production = with(&[]).unwrap();
        assert!(!production.auth_two_factor);
        assert!(
            !with(&[("VINK_AUTH_TWO_FACTOR", "disabled")])
                .unwrap()
                .auth_two_factor
        );
        assert!(
            with(&[("VINK_AUTH_TWO_FACTOR", "enabled")])
                .unwrap()
                .auth_two_factor
        );
        assert!(with(&[("VINK_AUTH_TWO_FACTOR", "yes")]).is_err());
        assert!(
            !production.sign_in_enabled,
            "closed by default in production"
        );
        assert!(
            !production.auth_google_enabled,
            "Google sign-in is disabled by default in production"
        );
        assert!(
            !with(&[("VINK_PROFILE", "local")])
                .unwrap()
                .auth_google_enabled,
            "Google sign-in is disabled by default in local too"
        );
        assert!(
            with(&[("VINK_PROFILE", "local"), ("VINK_AUTH_GOOGLE", "enabled")])
                .unwrap()
                .auth_google_enabled
        );
        assert!(
            with(&[
                ("VINK_AUTH_SIGN_IN", "enabled"),
                ("VINK_AUTH_GOOGLE", "enabled"),
            ])
            .unwrap()
            .auth_google_enabled
        );
        let error = with(&[("VINK_AUTH_GOOGLE", "enabled")]).unwrap_err();
        assert!(error.to_string().contains("VINK_AUTH_SIGN_IN=enabled"));
        let error = with(&[("VINK_AUTH_GOOGLE", "yes")]).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("expected `enabled` or `disabled`")
        );
        let error = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PUBLIC_ORIGIN", "https://vink.example"),
            ("VINK_PROFILE", "local"),
            ("VINK_AUTH_GOOGLE", "enabled"),
        ])
        .unwrap_err();
        assert!(error.to_string().contains("VINK_IDENTITY_SOCKET"));
        // Bot tokens (#1280): off in every profile, and only with an Identity to verify them.
        assert!(!production.automation_enabled);
        let local = with(&[("VINK_PROFILE", "local")]).unwrap();
        assert!(!local.automation_enabled);
        for (value, enabled) in [("enabled", true), ("disabled", false), (" ", false)] {
            let config = with(&[("VINK_AUTOMATION", value)]).unwrap();
            assert_eq!(config.automation_enabled, enabled, "{value:?}");
        }
        let error = with(&[("VINK_AUTOMATION", "yes")]).unwrap_err();
        assert!(error.to_string().contains("VINK_AUTOMATION: expected"));
        let error = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PROFILE", "local"),
            ("VINK_AUTOMATION", "enabled"),
        ])
        .unwrap_err();
        assert!(error.to_string().contains("needs VINK_IDENTITY_SOCKET"));
        assert!(production.trusted_proxies.is_empty());
        assert!(
            with(&[("VINK_AUTH_SIGN_IN", "enabled")])
                .unwrap()
                .sign_in_enabled
        );
        assert!(with(&[("VINK_PROFILE", "local")]).unwrap().sign_in_enabled);
        assert!(
            !with(&[("VINK_PROFILE", "local"), ("VINK_AUTH_SIGN_IN", "disabled")])
                .unwrap()
                .sign_in_enabled
        );
        let error = with(&[("VINK_AUTH_SIGN_IN", "yes")]).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("expected `enabled` or `disabled`")
        );
        let error = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PUBLIC_ORIGIN", "https://vink.example"),
            ("VINK_AUTH_SIGN_IN", "enabled"),
        ])
        .unwrap_err();
        assert!(error.to_string().contains("needs VINK_IDENTITY_SOCKET"));
        let proxies = with(&[("VINK_TRUSTED_PROXIES", "10.0.0.0/8, 2001:db8::/32")]).unwrap();
        assert!(proxies.trusted_proxies.trusts("10.9.9.9".parse().unwrap()));
        let error = with(&[("VINK_TRUSTED_PROXIES", "10.0.0.0/8, *")]).unwrap_err();
        assert!(
            error.to_string().contains("`*` is not an IP address"),
            "{error}"
        );

        assert!(
            production.work_view_digest_key.is_none(),
            "production fails closed when VINK_WORK_VIEW_DIGEST_KEY is absent"
        );
        assert!(
            with(&[("VINK_PROFILE", "local")])
                .unwrap()
                .work_view_digest_key
                .is_some()
        );
        let hex = "ab".repeat(32);
        let configured = with(&[("VINK_WORK_VIEW_DIGEST_KEY", &hex)]).unwrap();
        assert_eq!(
            configured.work_view_digest_key,
            Some(ViewDigestKey::from_bytes([0xab; 32]))
        );
        assert!(
            !format!("{configured:?}").contains(&hex),
            "Debug must never expose key material"
        );
        let bad_key = with(&[("VINK_WORK_VIEW_DIGEST_KEY", "not-hex")]).unwrap_err();
        assert!(
            bad_key
                .to_string()
                .contains("VINK_WORK_VIEW_DIGEST_KEY: expected 64 hexadecimal digits"),
            "{bad_key}"
        );
    }

    /// #1215: no profile accepts author images until an operator names a private directory.
    #[test]
    fn media_uploads_are_off_until_a_private_directory_is_named() {
        let with = |extra: &[(&str, &str)]| {
            let mut pairs = vec![("DATABASE_URL", URL), ("VINK_PROFILE", "local")];
            pairs.extend_from_slice(extra);
            load(&pairs)
        };
        let root = ("VINK_MEDIA_ROOT", "/var/lib/vink-app/media");
        let off = with(&[]).unwrap();
        assert_eq!((off.media_root, off.media_uploads), (None, false));
        // The directory alone keeps existing images readable while no new one is taken.
        for extra in [&[root][..], &[root, ("VINK_MEDIA_UPLOADS", "disabled")]] {
            let reads = with(extra).unwrap();
            assert_eq!(reads.media_root, Some(PathBuf::from(root.1)));
            assert!(!reads.media_uploads);
        }
        let enabled = with(&[root, ("VINK_MEDIA_UPLOADS", "enabled")]).unwrap();
        assert_eq!(enabled.media_root, Some(PathBuf::from(root.1)));
        assert!(enabled.media_uploads);
        assert!(!format!("{enabled:?}").contains(root.1));
        for extra in [
            &[("VINK_MEDIA_UPLOADS", "enabled")][..],
            &[
                ("VINK_MEDIA_UPLOADS", "enabled"),
                ("VINK_MEDIA_ROOT", "target/media"),
            ],
            &[("VINK_MEDIA_ROOT", "target/media")],
        ] {
            let error = with(extra).unwrap_err().to_string();
            assert!(error.contains("VINK_MEDIA_ROOT"), "{error}");
        }
        let error = with(&[root, ("VINK_MEDIA_UPLOADS", "yes")]).unwrap_err();
        assert!(error.to_string().contains("VINK_MEDIA_UPLOADS: expected"));
    }

    #[test]
    fn legal_drafts_are_visible_by_default_in_both_profiles() {
        let with = |extra: &[(&str, &str)]| {
            let mut pairs = vec![("DATABASE_URL", URL), ("VINK_PROFILE", "local")];
            pairs.extend_from_slice(extra);
            load(&pairs)
        };
        assert!(with(&[]).unwrap().legal_draft);
        let production = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PUBLIC_ORIGIN", "https://vink.example"),
        ])
        .unwrap();
        assert_eq!(production.profile, Profile::Production);
        assert!(production.legal_draft);
        assert!(
            !with(&[("VINK_LEGAL_DRAFT", "disabled")])
                .unwrap()
                .legal_draft
        );
        assert!(
            with(&[("VINK_LEGAL_DRAFT", "enabled")])
                .unwrap()
                .legal_draft
        );
        let error = with(&[("VINK_LEGAL_DRAFT", "true")]).unwrap_err();
        assert!(error.to_string().contains("VINK_LEGAL_DRAFT: expected"));
    }

    #[test]
    fn migrate_reads_only_its_own_credential() {
        let migrate = |pairs: &[(&str, &str)]| {
            let env: HashMap<String, String> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            MigrateConfig::from_lookup(|key| env.get(key).cloned())
        };
        let error = migrate(&[("DATABASE_URL", URL)]).unwrap_err();
        assert_eq!(error.problems.len(), 1, "{error}");
        assert!(error.problems[0].starts_with("VINK_MIGRATE_DATABASE_URL: missing"));

        let error =
            migrate(&[("VINK_MIGRATE_DATABASE_URL", "mysql://m:secret@db/vink")]).unwrap_err();
        assert!(!error.to_string().contains("secret"), "{error}");

        let config = migrate(&[("VINK_MIGRATE_DATABASE_URL", URL)]).unwrap();
        assert_eq!(config.database_url, URL);
        assert!(!format!("{config:?}").contains("secret"));
    }

    /// #744 AC-03/AC-07: the Staff entrance is closed by default, needs its own host and the
    /// Identity process, and production starts no Staff session without explicit activation.
    #[test]
    fn staff_entrance_is_closed_by_default_and_isolated_by_host() {
        const SOCKET: (&str, &str) = ("VINK_IDENTITY_SOCKET", "/run/vink-identity/identity.sock");
        const UID: (&str, &str) = ("VINK_IDENTITY_SERVER_UID", "990");
        const PUBLIC: (&str, &str) = ("VINK_PUBLIC_ORIGIN", "https://vink.example");
        let base = [("DATABASE_URL", URL), PUBLIC, SOCKET, UID];
        assert_eq!(load(&base).unwrap().staff, None);
        let with = |extra: &[(&'static str, &'static str)]| {
            let mut env = base.to_vec();
            env.extend_from_slice(extra);
            load(&env)
        };
        let production = with(&[("VINK_STAFF_ORIGIN", "https://admin.vink.example/")]).unwrap();
        assert_eq!(
            production.staff,
            Some(StaffSettings {
                origin: "https://admin.vink.example".into(),
                sign_in_enabled: false,
            })
        );
        assert!(
            with(&[
                ("VINK_STAFF_ORIGIN", "https://admin.vink.example"),
                ("VINK_STAFF_SIGN_IN", "enabled"),
            ])
            .unwrap()
            .staff
            .unwrap()
            .sign_in_enabled
        );
        let local = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PROFILE", "local"),
            ("VINK_PUBLIC_ORIGIN", "http://127.0.0.1:3000"),
            ("VINK_STAFF_ORIGIN", "http://localhost:3000"),
            SOCKET,
            UID,
        ])
        .unwrap();
        assert!(local.staff.unwrap().sign_in_enabled);
        for (extra, needle) in [
            (
                &[("VINK_STAFF_ORIGIN", "https://vink.example:8443")][..],
                "another host",
            ),
            (
                &[("VINK_STAFF_ORIGIN", "https://vink.example")][..],
                "another host",
            ),
            (
                &[("VINK_STAFF_ORIGIN", "admin.vink.example")][..],
                "VINK_STAFF_ORIGIN: expected",
            ),
            (
                &[("VINK_STAFF_SIGN_IN", "enabled")][..],
                "VINK_STAFF_SIGN_IN: set without",
            ),
            (
                &[
                    ("VINK_STAFF_ORIGIN", "https://admin.vink.example"),
                    ("VINK_STAFF_SIGN_IN", "yes"),
                ][..],
                "VINK_STAFF_SIGN_IN: expected",
            ),
        ] {
            let error = with(extra).unwrap_err().to_string();
            assert!(error.contains(needle), "{extra:?}: {error}");
        }
        let error = load(&[
            ("DATABASE_URL", URL),
            PUBLIC,
            ("VINK_STAFF_ORIGIN", "https://admin.vink.example"),
        ])
        .unwrap_err()
        .to_string();
        assert!(error.contains("needs VINK_IDENTITY_SOCKET"), "{error}");
        assert_eq!(origin_host("http://[::1]:3000"), "::1");
        assert_eq!(
            origin_host("https://admin.vink.example"),
            "admin.vink.example"
        );
    }

    #[test]
    fn origin_must_not_have_a_path() {
        let error = load(&[
            ("DATABASE_URL", URL),
            ("VINK_PUBLIC_ORIGIN", "https://vink.example/app"),
        ])
        .unwrap_err();
        assert!(error.to_string().contains("VINK_PUBLIC_ORIGIN: expected"));
        assert_eq!(
            normalize_origin("https://vink.example/"),
            Some("https://vink.example".into())
        );
    }
}
