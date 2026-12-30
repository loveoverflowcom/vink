//! Process configuration read from the environment. [`ServeConfig`] uses the Identity runtime
//! credential; [`MigrateConfig`] uses only the Identity migration credential. Variables are
//! prefixed `VINK_IDENTITY_` so one environment can also hold the App's settings without a
//! process reading the other's credential.
//!
//! Validation collects every problem at once and never echoes a database URL.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use crate::google::{GoogleSettings, validate_proxy_url, validate_redirect_uri};
use crate::mail::ResendSettings;

/// `sun_path` is 104 bytes on macOS and 108 on Linux, including the terminator.
pub(crate) const MAX_SOCKET_PATH: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Text,
    Json,
}

/// Which authority `serve` runs (D-05, ACC-03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorityChoice {
    /// Default: every verification answers `authority_not_configured`.
    NotConfigured,
    /// `VINK_IDENTITY_AUTHORITY=email-code`: native accounts proven by a one-time code, mailed
    /// by the delivery worker through `mail`.
    EmailCode {
        mail: MailChoice,
        /// `VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT`: codes per 10 minutes across all addresses.
        global_challenge_limit: Option<i64>,
    },
    /// `VINK_IDENTITY_AUTHORITY=password`: native accounts with username/password credentials,
    /// no mail transport required.
    Password,
    /// `VINK_IDENTITY_AUTHORITY=native`: native accounts with both password and email-code methods.
    Native {
        mail: MailChoice,
        global_challenge_limit: Option<i64>,
        google: Option<GoogleSettings>,
    },
}

/// `VINK_IDENTITY_MAIL_TRANSPORT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailChoice {
    /// `local-outbox` (`VINK_IDENTITY_LOCAL_OUTBOX`): files on this machine; development only.
    LocalOutbox(PathBuf),
    /// `resend-api`: HTTPS email submission using an on-disk sending key.
    Resend(ResendSettings),
}

impl MailChoice {
    pub fn label(&self) -> &'static str {
        match self {
            MailChoice::LocalOutbox(_) => "local_outbox",
            MailChoice::Resend(_) => "resend_api",
        }
    }
}

const RESEND_KEYS: [&str; 4] = [
    "VINK_IDENTITY_RESEND_API_KEY_FILE",
    "VINK_IDENTITY_RESEND_FROM",
    "VINK_IDENTITY_RESEND_TIMEOUT_SECONDS",
    "VINK_IDENTITY_RESEND_PROXY",
];

const GOOGLE_KEYS: [&str; 5] = [
    "VINK_IDENTITY_GOOGLE_REALM",
    "VINK_IDENTITY_GOOGLE_CLIENT_ID",
    "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE",
    "VINK_IDENTITY_GOOGLE_REDIRECT_URI",
    "VINK_IDENTITY_GOOGLE_PROXY",
];

#[cfg(not(feature = "google-fixture"))]
const GOOGLE_FIXTURE_KEYS: [&str; 2] = [
    "VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL",
    "VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL",
];

/// Loopback token/JWKS endpoints for running the real `vink-identity` binary against a local
/// fake OIDC issuer when compiled with `--features google-fixture`.
#[cfg(feature = "google-fixture")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleFixtureIssuer {
    pub token_url: reqwest::Url,
    pub jwks_url: reqwest::Url,
}

fn google_settings(
    mail: Option<&MailChoice>,
    value: &dyn Fn(&str) -> Option<String>,
    https_only: bool,
    problems: &mut Vec<String>,
) -> Option<GoogleSettings> {
    let client_id = value("VINK_IDENTITY_GOOGLE_CLIENT_ID");
    if let Some(ref id) = client_id {
        if id.len() > 256 || id.chars().any(|c| c.is_whitespace() || c.is_control()) {
            problems.push("VINK_IDENTITY_GOOGLE_CLIENT_ID: invalid client id".into());
        }
    } else {
        problems.push("VINK_IDENTITY_GOOGLE_CLIENT_ID: missing".into());
    }
    let client_secret_file = value("VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE").map(PathBuf::from);
    if client_secret_file.is_none() {
        problems.push(
            "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE: missing (private 0600 secret file)".into(),
        );
    }
    let redirect_uri = value("VINK_IDENTITY_GOOGLE_REDIRECT_URI");
    if let Some(ref uri) = redirect_uri {
        if let Err(msg) = validate_redirect_uri(uri, https_only) {
            problems.push(format!("VINK_IDENTITY_GOOGLE_REDIRECT_URI: {msg}"));
        }
    } else {
        problems.push("VINK_IDENTITY_GOOGLE_REDIRECT_URI: missing".into());
    }
    let proxy = value("VINK_IDENTITY_GOOGLE_PROXY");
    if let Some(ref raw_proxy) = proxy
        && let Err(msg) = validate_proxy_url(raw_proxy)
    {
        problems.push(format!("VINK_IDENTITY_GOOGLE_PROXY: {msg}"));
    }
    if https_only && proxy.is_none() {
        problems.push("VINK_IDENTITY_GOOGLE_PROXY: required for Google HTTPS".into());
    }
    let realm = value("VINK_IDENTITY_GOOGLE_REALM");
    // `mail` is also `None` for an incomplete Resend group, which reports its own problems.
    let resend_api =
        value("VINK_IDENTITY_MAIL_TRANSPORT").is_some_and(|raw| raw.trim() == "resend-api");
    if resend_api && !matches!(realm.as_deref(), Some("prod" | "test")) {
        problems.push("VINK_IDENTITY_GOOGLE_REALM: expected test or prod with Resend".into());
    } else if !resend_api && realm.is_some() {
        problems.push("VINK_IDENTITY_GOOGLE_REALM: requires resend-api".into());
    }
    if let Some(MailChoice::Resend(resend)) = mail {
        let endpoint = |raw: &str| validate_proxy_url(raw).ok();
        let mail_proxy = resend.proxy.as_deref().and_then(endpoint);
        if client_secret_file.as_ref() == Some(&resend.key_file)
            || mail_proxy.is_none()
            || proxy.as_deref().and_then(endpoint) == mail_proxy
        {
            problems.push("Google and Resend need separate files and explicit proxies".into());
        }
    }
    Some(GoogleSettings {
        realm,
        client_id: client_id?,
        client_secret_file: client_secret_file?,
        redirect_uri: redirect_uri?,
        proxy,
    })
}

#[cfg(feature = "google-fixture")]
fn google_fixture_issuer(
    value: &dyn Fn(&str) -> Option<String>,
    problems: &mut Vec<String>,
) -> Option<GoogleFixtureIssuer> {
    let token_raw = value("VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL");
    let jwks_raw = value("VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL");
    if token_raw.is_none() && jwks_raw.is_none() {
        return None;
    }
    let token_url = match token_raw {
        Some(raw) => match crate::google::validate_fixture_endpoint(&raw) {
            Ok(url) => Some(url),
            Err(msg) => {
                problems.push(format!("VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL: {msg}"));
                None
            }
        },
        None => {
            problems.push("VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL: missing".into());
            None
        }
    };
    let jwks_url = match jwks_raw {
        Some(raw) => match crate::google::validate_fixture_endpoint(&raw) {
            Ok(url) => Some(url),
            Err(msg) => {
                problems.push(format!("VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL: {msg}"));
                None
            }
        },
        None => {
            problems.push("VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL: missing".into());
            None
        }
    };
    Some(GoogleFixtureIssuer {
        token_url: token_url?,
        jwks_url: jwks_url?,
    })
}

fn resend_settings(
    value: &dyn Fn(&str) -> Option<String>,
    problems: &mut Vec<String>,
) -> Option<ResendSettings> {
    let key_file = value("VINK_IDENTITY_RESEND_API_KEY_FILE").map(PathBuf::from);
    if key_file.is_none() {
        problems.push("VINK_IDENTITY_RESEND_API_KEY_FILE: missing (private secret file)".into());
    }
    let from = value("VINK_IDENTITY_RESEND_FROM");
    if from.is_none() {
        problems.push(
            "VINK_IDENTITY_RESEND_FROM: missing (mailbox on a verified sender domain)".into(),
        );
    }
    let timeout = match value("VINK_IDENTITY_RESEND_TIMEOUT_SECONDS") {
        None => 10,
        Some(raw) => match raw.parse::<u64>() {
            Ok(seconds) if (1..=30).contains(&seconds) => seconds,
            _ => {
                problems.push("VINK_IDENTITY_RESEND_TIMEOUT_SECONDS: expected 1–30".into());
                10
            }
        },
    };
    Some(ResendSettings {
        key_file: key_file?,
        from: from?,
        timeout: Duration::from_secs(timeout),
        proxy: value("VINK_IDENTITY_RESEND_PROXY"),
    })
}

#[derive(Clone)]
pub struct ServeConfig {
    pub factor_keys: crate::factor_keys::FactorKeys,
    pub database_url: String,
    /// Unix socket the private contract is served on; there is no TCP listener.
    pub socket: PathBuf,
    /// The only OS user whose connections may call the contract. `None` keeps the contract
    /// closed: every call is refused and readiness reports `callers: not_configured`.
    pub caller_uid: Option<u32>,
    pub authority: AuthorityChoice,
    #[cfg(feature = "google-fixture")]
    pub google_fixture: Option<Box<GoogleFixtureIssuer>>,
    pub log_format: LogFormat,
}

impl fmt::Debug for ServeConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = f.debug_struct("ServeConfig");
        s.field("database_url", &"<redacted>")
            .field("socket", &self.socket)
            .field("caller_uid", &self.caller_uid)
            .field("authority", &self.authority);
        #[cfg(feature = "google-fixture")]
        s.field("google_fixture", &self.google_fixture.is_some());
        s.field("log_format", &self.log_format).finish()
    }
}

/// `vink-identity account …`: operator commands on the runtime credential.
#[derive(Clone)]
pub struct OperatorConfig {
    pub database_url: String,
    pub log_format: LogFormat,
}

impl fmt::Debug for OperatorConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OperatorConfig")
            .field("database_url", &"<redacted>")
            .field("log_format", &self.log_format)
            .finish()
    }
}

impl OperatorConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();
        let value = |key: &str| get(key).filter(|v| !v.trim().is_empty());
        let database_url = database_url(
            "VINK_IDENTITY_DATABASE_URL",
            value("VINK_IDENTITY_DATABASE_URL"),
            "PostgreSQL URL of the Identity runtime role",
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
        write!(f, "see services/vink-identity/README.md")
    }
}

impl std::error::Error for ConfigError {}

impl ServeConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();
        let value = |key: &str| get(key).filter(|v| !v.trim().is_empty());
        let database_url = database_url(
            "VINK_IDENTITY_DATABASE_URL",
            value("VINK_IDENTITY_DATABASE_URL"),
            "PostgreSQL URL of the Identity runtime role",
            &mut problems,
        );
        let socket = match value("VINK_IDENTITY_SOCKET") {
            None => {
                problems
                    .push("VINK_IDENTITY_SOCKET: missing (path of the private Unix socket)".into());
                PathBuf::new()
            }
            Some(path) if path.len() > MAX_SOCKET_PATH => {
                problems.push(format!(
                    "VINK_IDENTITY_SOCKET: longer than {MAX_SOCKET_PATH} bytes, the Unix socket path limit"
                ));
                PathBuf::new()
            }
            Some(path) => PathBuf::from(path),
        };
        let caller_uid = match value("VINK_IDENTITY_CALLER_UID") {
            None => None,
            Some(raw) => match raw.trim().parse::<u32>() {
                Ok(uid) => Some(uid),
                Err(_) => {
                    problems.push("VINK_IDENTITY_CALLER_UID: expected a numeric user id".into());
                    None
                }
            },
        };
        #[cfg(feature = "google-fixture")]
        let google_fixture = google_fixture_issuer(&value, &mut problems).map(Box::new);
        #[cfg(not(feature = "google-fixture"))]
        if GOOGLE_FIXTURE_KEYS.iter().any(|key| value(key).is_some()) {
            problems.push(
                "VINK_IDENTITY_GOOGLE_FIXTURE_*: not available in default builds (build with --features google-fixture)".into(),
            );
        }
        #[cfg(feature = "google-fixture")]
        let allow_http_redirect = google_fixture.is_some();
        #[cfg(not(feature = "google-fixture"))]
        let allow_http_redirect = false;
        let authority = authority(&value, !allow_http_redirect, &mut problems);
        #[cfg(feature = "google-fixture")]
        if google_fixture.is_some() {
            match &authority {
                AuthorityChoice::Native {
                    mail: MailChoice::LocalOutbox(_),
                    google: Some(settings),
                    ..
                } => {
                    if settings.proxy.is_some() {
                        problems.push(
                            "VINK_IDENTITY_GOOGLE_PROXY: not used with VINK_IDENTITY_GOOGLE_FIXTURE_*"
                                .into(),
                        );
                    }
                }
                AuthorityChoice::Native { google: None, .. } => {
                    problems.push(
                        "VINK_IDENTITY_GOOGLE_FIXTURE_*: requires VINK_IDENTITY_GOOGLE_* settings"
                            .into(),
                    );
                }
                _ => {
                    problems.push(
                        "VINK_IDENTITY_GOOGLE_FIXTURE_*: requires VINK_IDENTITY_AUTHORITY=native with local-outbox"
                            .into(),
                    );
                }
            }
        }
        let log_format = log_format(value("VINK_LOG_FORMAT"), &mut problems);
        if problems.is_empty() {
            Ok(Self {
                database_url,
                socket,
                caller_uid,
                factor_keys: value("VINK_IDENTITY_TOTP_KEYS_FILE")
                    .and_then(|path| {
                        crate::factor_keys::FactorKeys::load(std::path::Path::new(&path))
                    })
                    .unwrap_or_default(),
                authority,
                #[cfg(feature = "google-fixture")]
                google_fixture,
                log_format,
            })
        } else {
            Err(ConfigError { problems })
        }
    }
}

/// Reads the authority and its explicit mail transport. Inline API keys are never accepted.
fn authority(
    value: &dyn Fn(&str) -> Option<String>,
    google_https_only: bool,
    problems: &mut Vec<String>,
) -> AuthorityChoice {
    if value("VINK_IDENTITY_RESEND_API_KEY").is_some() {
        problems.push(
            "VINK_IDENTITY_RESEND_API_KEY: not accepted; use VINK_IDENTITY_RESEND_API_KEY_FILE"
                .into(),
        );
    }
    if value("VINK_IDENTITY_GOOGLE_CLIENT_SECRET").is_some() {
        problems.push(
            "VINK_IDENTITY_GOOGLE_CLIENT_SECRET: not accepted; use VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE"
                .into(),
        );
    }
    if [
        "VINK_IDENTITY_SMTP_PROVIDER",
        "VINK_IDENTITY_SMTP_HOST",
        "VINK_IDENTITY_SMTP_PORT",
        "VINK_IDENTITY_SMTP_SECURITY",
        "VINK_IDENTITY_SMTP_USERNAME",
        "VINK_IDENTITY_SMTP_PASSWORD",
        "VINK_IDENTITY_SMTP_PASSWORD_FILE",
        "VINK_IDENTITY_SMTP_TIMEOUT_SECONDS",
        "VINK_IDENTITY_MAIL_FROM",
        "VINK_IDENTITY_RESEND_ENDPOINT",
    ]
    .iter()
    .any(|key| value(key).is_some())
    {
        problems.push("legacy SMTP settings and custom Resend endpoints are not supported".into());
    }
    let outbox = value("VINK_IDENTITY_LOCAL_OUTBOX");
    let resend_set = RESEND_KEYS.iter().any(|key| value(key).is_some());
    let google_set = GOOGLE_KEYS.iter().any(|key| value(key).is_some());
    let transport = value("VINK_IDENTITY_MAIL_TRANSPORT").map(|t| t.trim().to_string());
    let global = value("VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT");
    match value("VINK_IDENTITY_AUTHORITY").as_deref().map(str::trim) {
        None => {
            for (set, key) in [
                (outbox.is_some(), "VINK_IDENTITY_LOCAL_OUTBOX"),
                (transport.is_some(), "VINK_IDENTITY_MAIL_TRANSPORT"),
                (resend_set, "VINK_IDENTITY_RESEND_*"),
                (global.is_some(), "VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT"),
                (google_set, "VINK_IDENTITY_GOOGLE_*"),
            ] {
                if set {
                    let req = if key == "VINK_IDENTITY_GOOGLE_*" {
                        "VINK_IDENTITY_AUTHORITY=native"
                    } else {
                        "VINK_IDENTITY_AUTHORITY=email-code or native"
                    };
                    problems.push(format!("{key}: only valid with {req}"));
                }
            }
            AuthorityChoice::NotConfigured
        }
        Some("password") => {
            for (set, key) in [
                (outbox.is_some(), "VINK_IDENTITY_LOCAL_OUTBOX"),
                (transport.is_some(), "VINK_IDENTITY_MAIL_TRANSPORT"),
                (resend_set, "VINK_IDENTITY_RESEND_*"),
                (global.is_some(), "VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT"),
                (google_set, "VINK_IDENTITY_GOOGLE_*"),
            ] {
                if set {
                    problems.push(format!(
                        "{key}: not used with VINK_IDENTITY_AUTHORITY=password (password does not send mail)"
                    ));
                }
            }
            AuthorityChoice::Password
        }
        Some(kind @ ("email-code" | "native")) => {
            let global_challenge_limit = match global {
                None => None,
                Some(raw) => match raw.trim().parse::<i64>() {
                    Ok(limit) if limit > 0 => Some(limit),
                    _ => {
                        problems.push(
                            "VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT: expected a positive integer \
                             (codes per 10 minutes)"
                                .into(),
                        );
                        None
                    }
                },
            };
            // Without an explicit transport, a local outbox keeps the spike's configuration.
            let choice = transport.as_deref().or(outbox
                .as_ref()
                .filter(|_| !resend_set)
                .map(|_| "local-outbox"));
            let mail = match choice {
                Some("local-outbox") => {
                    if resend_set {
                        problems
                            .push("VINK_IDENTITY_RESEND_*: not used with the local outbox".into());
                    }
                    match outbox {
                        Some(dir) => Some(MailChoice::LocalOutbox(PathBuf::from(dir))),
                        None => {
                            problems.push(
                                "VINK_IDENTITY_LOCAL_OUTBOX: missing (directory of the local \
                                 outbox)"
                                    .into(),
                            );
                            None
                        }
                    }
                }
                Some("resend-api") => {
                    if outbox.is_some() {
                        problems.push(
                            "VINK_IDENTITY_LOCAL_OUTBOX: not used with Resend; remove it".into(),
                        );
                    }
                    resend_settings(value, problems).map(MailChoice::Resend)
                }
                Some(_) => {
                    problems.push(
                        "VINK_IDENTITY_MAIL_TRANSPORT: expected `resend-api` or `local-outbox`"
                            .into(),
                    );
                    None
                }
                None => {
                    problems.push(
                        "VINK_IDENTITY_MAIL_TRANSPORT: missing (`resend-api`, or `local-outbox` for \
                         development)"
                            .into(),
                    );
                    None
                }
            };
            let google = if kind == "native" {
                google_set
                    .then(|| google_settings(mail.as_ref(), value, google_https_only, problems))
                    .flatten()
            } else {
                if google_set {
                    problems.push(
                        "VINK_IDENTITY_GOOGLE_*: only valid with VINK_IDENTITY_AUTHORITY=native"
                            .into(),
                    );
                }
                None
            };
            match mail {
                Some(mail) if kind == "email-code" => AuthorityChoice::EmailCode {
                    mail,
                    global_challenge_limit,
                },
                Some(mail) => AuthorityChoice::Native {
                    mail,
                    global_challenge_limit,
                    google,
                },
                None => AuthorityChoice::NotConfigured,
            }
        }
        Some(other) => {
            problems.push(format!(
                "VINK_IDENTITY_AUTHORITY: expected `password`, `email-code`, `native` or unset, got `{other}`"
            ));
            AuthorityChoice::NotConfigured
        }
    }
}

/// `vink-identity mail test <address>`: only the mail settings of `serve`.
#[derive(Debug, Clone)]
pub struct MailConfig {
    pub mail: MailChoice,
    pub log_format: LogFormat,
}

impl MailConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();
        let value = |key: &str| get(key).filter(|v| !v.trim().is_empty());
        let authority = authority(&value, true, &mut problems);
        let log_format = log_format(value("VINK_LOG_FORMAT"), &mut problems);
        match authority {
            AuthorityChoice::EmailCode { mail, .. } | AuthorityChoice::Native { mail, .. } if problems.is_empty() => {
                Ok(Self { mail, log_format })
            }
            _ if problems.is_empty() => Err(ConfigError {
                problems: vec![
                    "VINK_IDENTITY_AUTHORITY: `native` or `email-code` with a mail transport is needed to \
                     test mail"
                        .into(),
                ],
            }),
            _ => Err(ConfigError { problems }),
        }
    }
}

impl MigrateConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads only `VINK_IDENTITY_MIGRATE_DATABASE_URL`; the runtime credential is never a
    /// fallback.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();
        let value = |key: &str| get(key).filter(|v| !v.trim().is_empty());
        let database_url = database_url(
            "VINK_IDENTITY_MIGRATE_DATABASE_URL",
            value("VINK_IDENTITY_MIGRATE_DATABASE_URL"),
            "PostgreSQL URL of the Identity migration role",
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    const URL: &str = "postgres://vink_identity_runtime:secret@127.0.0.1:5432/vink_identity";

    #[test]
    fn serve_reports_every_missing_setting_without_secrets() {
        let vars = env(&[("VINK_IDENTITY_CALLER_UID", "app")]);
        let error = ServeConfig::from_lookup(|k| vars.get(k).cloned()).unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("VINK_IDENTITY_DATABASE_URL: missing"),
            "{text}"
        );
        assert!(text.contains("VINK_IDENTITY_SOCKET: missing"), "{text}");
        assert!(
            text.contains("VINK_IDENTITY_CALLER_UID: expected"),
            "{text}"
        );

        let vars = env(&[("VINK_IDENTITY_DATABASE_URL", "mysql://u:secret@db/x")]);
        let error = ServeConfig::from_lookup(|k| vars.get(k).cloned()).unwrap_err();
        assert!(!error.to_string().contains("secret"), "{error}");
    }

    #[test]
    fn serve_does_not_read_app_credentials_and_caller_is_optional() {
        let vars = env(&[
            ("DATABASE_URL", URL),
            ("VINK_IDENTITY_SOCKET", "/run/vink/identity.sock"),
        ]);
        let error = ServeConfig::from_lookup(|k| vars.get(k).cloned()).unwrap_err();
        assert_eq!(error.problems.len(), 1, "{error}");

        let vars = env(&[
            ("VINK_IDENTITY_DATABASE_URL", URL),
            ("VINK_IDENTITY_SOCKET", "/run/vink/identity.sock"),
        ]);
        let config = ServeConfig::from_lookup(|k| vars.get(k).cloned()).unwrap();
        assert_eq!(config.caller_uid, None);
        assert!(!format!("{config:?}").contains("secret"));
    }

    #[test]
    fn socket_path_must_fit_the_unix_limit() {
        let long = format!("/{}", "s".repeat(MAX_SOCKET_PATH));
        let vars = env(&[
            ("VINK_IDENTITY_DATABASE_URL", URL),
            ("VINK_IDENTITY_SOCKET", &long),
        ]);
        let error = ServeConfig::from_lookup(|k| vars.get(k).cloned()).unwrap_err();
        assert!(
            error.to_string().contains("Unix socket path limit"),
            "{error}"
        );
    }

    #[test]
    fn the_email_code_authority_needs_a_mail_transport_and_nothing_else_is_accepted() {
        let base = [
            ("VINK_IDENTITY_DATABASE_URL", URL),
            ("VINK_IDENTITY_SOCKET", "/run/vink/identity.sock"),
        ];
        let with = |extra: &[(&str, &str)]| {
            let mut pairs = base.to_vec();
            pairs.extend_from_slice(extra);
            let vars = env(&pairs);
            ServeConfig::from_lookup(|k| vars.get(k).cloned())
        };
        assert_eq!(with(&[]).unwrap().authority, AuthorityChoice::NotConfigured);
        // The spike's configuration still means the local outbox.
        let local = AuthorityChoice::EmailCode {
            mail: MailChoice::LocalOutbox(PathBuf::from("/run/vink/outbox")),
            global_challenge_limit: None,
        };
        assert_eq!(
            with(&[
                ("VINK_IDENTITY_AUTHORITY", "email-code"),
                ("VINK_IDENTITY_LOCAL_OUTBOX", "/run/vink/outbox"),
            ])
            .unwrap()
            .authority,
            local
        );
        assert_eq!(
            with(&[
                ("VINK_IDENTITY_AUTHORITY", "email-code"),
                ("VINK_IDENTITY_MAIL_TRANSPORT", "local-outbox"),
                ("VINK_IDENTITY_LOCAL_OUTBOX", "/run/vink/outbox"),
            ])
            .unwrap()
            .authority,
            local
        );
        assert_eq!(
            with(&[("VINK_IDENTITY_AUTHORITY", "password")])
                .unwrap()
                .authority,
            AuthorityChoice::Password
        );
        for (extra, expected) in [
            (
                &[("VINK_IDENTITY_AUTHORITY", "email-code")][..],
                "VINK_IDENTITY_MAIL_TRANSPORT: missing",
            ),
            (
                &[("VINK_IDENTITY_LOCAL_OUTBOX", "/run/vink/outbox")][..],
                "only valid with",
            ),
            (
                &[("VINK_IDENTITY_RESEND_FROM", "mail@example.vn")][..],
                "only valid with",
            ),
            (
                &[
                    ("VINK_IDENTITY_AUTHORITY", "password"),
                    ("VINK_IDENTITY_LOCAL_OUTBOX", "/run/vink/outbox"),
                ][..],
                "not used with VINK_IDENTITY_AUTHORITY=password",
            ),
            (
                &[("VINK_IDENTITY_AUTHORITY", "unsupported")][..],
                "VINK_IDENTITY_AUTHORITY: expected",
            ),
            (
                &[
                    ("VINK_IDENTITY_AUTHORITY", "email-code"),
                    ("VINK_IDENTITY_MAIL_TRANSPORT", "sendgrid"),
                ][..],
                "expected `resend-api` or `local-outbox`",
            ),
            (
                &[
                    ("VINK_IDENTITY_AUTHORITY", "email-code"),
                    ("VINK_IDENTITY_LOCAL_OUTBOX", "/run/vink/outbox"),
                    ("VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT", "0"),
                ][..],
                "GLOBAL_CHALLENGE_LIMIT: expected a positive",
            ),
        ] {
            let error = with(extra).unwrap_err().to_string();
            assert!(error.contains(expected), "{extra:?}: {error}");
        }
    }

    #[test]
    fn resend_needs_file_and_sender_with_no_implicit_fallback() {
        let base = [
            ("VINK_IDENTITY_AUTHORITY", "native"),
            ("VINK_IDENTITY_MAIL_TRANSPORT", "resend-api"),
            ("VINK_IDENTITY_RESEND_API_KEY_FILE", "/run/secrets/resend"),
            ("VINK_IDENTITY_RESEND_FROM", "Vink <no-reply@vink.vn>"),
        ];
        let with = |extra: &[(&str, &str)]| {
            let mut pairs = base.to_vec();
            pairs.extend_from_slice(extra);
            let vars = env(&pairs);
            MailConfig::from_lookup(|k| vars.get(k).cloned())
        };
        assert!(matches!(with(&[]).unwrap().mail, MailChoice::Resend(_)));
        for (key, raw, expected) in [
            (
                "VINK_IDENTITY_RESEND_API_KEY_FILE",
                "",
                "missing (private secret file)",
            ),
            ("VINK_IDENTITY_RESEND_FROM", "", "missing (mailbox"),
            (
                "VINK_IDENTITY_RESEND_API_KEY",
                "re_DO_NOT_PRINT",
                "not accepted",
            ),
            (
                "VINK_IDENTITY_RESEND_TIMEOUT_SECONDS",
                "31",
                "expected 1–30",
            ),
            (
                "VINK_IDENTITY_MAIL_TRANSPORT",
                "smtp",
                "expected `resend-api`",
            ),
            ("VINK_IDENTITY_SMTP_PASSWORD", "DO_NOT_PRINT", "legacy SMTP"),
            (
                "VINK_IDENTITY_LOCAL_OUTBOX",
                "/tmp/mail",
                "not used with Resend",
            ),
            (
                "VINK_IDENTITY_MAIL_TRANSPORT",
                "",
                "MAIL_TRANSPORT: missing",
            ),
        ] {
            let error = with(&[(key, raw)]).unwrap_err().to_string();
            assert!(error.contains(expected), "{key}: {error}");
            assert!(!error.contains("DO_NOT_PRINT"), "{error}");
        }
    }

    #[test]
    fn operator_commands_use_the_runtime_credential_only() {
        let vars = env(&[("VINK_IDENTITY_MIGRATE_DATABASE_URL", URL)]);
        assert!(OperatorConfig::from_lookup(|k| vars.get(k).cloned()).is_err());
        let vars = env(&[("VINK_IDENTITY_DATABASE_URL", URL)]);
        let config = OperatorConfig::from_lookup(|k| vars.get(k).cloned()).unwrap();
        assert!(!format!("{config:?}").contains("secret"));
    }

    #[test]
    fn migrate_reads_only_its_own_credential() {
        let vars = env(&[("VINK_IDENTITY_DATABASE_URL", URL), ("DATABASE_URL", URL)]);
        let error = MigrateConfig::from_lookup(|k| vars.get(k).cloned()).unwrap_err();
        assert_eq!(error.problems.len(), 1, "{error}");
        assert!(error.problems[0].starts_with("VINK_IDENTITY_MIGRATE_DATABASE_URL: missing"));

        let vars = env(&[("VINK_IDENTITY_MIGRATE_DATABASE_URL", URL)]);
        let config = MigrateConfig::from_lookup(|k| vars.get(k).cloned()).unwrap();
        assert!(!format!("{config:?}").contains("secret"));
    }

    #[test]
    fn google_sign_in_defaults_off_requires_native_and_rejects_partial_or_inline_secret() {
        let base = [
            ("VINK_IDENTITY_DATABASE_URL", URL),
            ("VINK_IDENTITY_SOCKET", "/run/vink/identity.sock"),
            ("VINK_IDENTITY_AUTHORITY", "native"),
            ("VINK_IDENTITY_MAIL_TRANSPORT", "local-outbox"),
            ("VINK_IDENTITY_LOCAL_OUTBOX", "/run/vink/outbox"),
        ];
        let with = |extra: &[(&str, &str)]| {
            let mut pairs = base.to_vec();
            pairs.extend_from_slice(extra);
            let vars = env(&pairs);
            ServeConfig::from_lookup(|k| vars.get(k).cloned())
        };
        assert!(matches!(
            with(&[]).unwrap().authority,
            AuthorityChoice::Native { google: None, .. }
        ));
        let full = [
            (
                "VINK_IDENTITY_GOOGLE_CLIENT_ID",
                "client.apps.googleusercontent.com",
            ),
            (
                "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE",
                "/run/secrets/google",
            ),
            (
                "VINK_IDENTITY_GOOGLE_REDIRECT_URI",
                "https://vink.example/api/v1/auth/google/callback",
            ),
            (
                "VINK_IDENTITY_GOOGLE_PROXY",
                "http://vink-google-egress:3128",
            ),
        ];
        assert!(
            with(&full[..3])
                .unwrap_err()
                .to_string()
                .contains("GOOGLE_PROXY")
        );
        let mut deployed = full.to_vec();
        deployed.extend([
            ("VINK_IDENTITY_MAIL_TRANSPORT", "resend-api"),
            ("VINK_IDENTITY_LOCAL_OUTBOX", ""),
            ("VINK_IDENTITY_RESEND_FROM", "no-reply@vink.test"),
            (
                "VINK_IDENTITY_RESEND_PROXY",
                "http://vink-resend-egress:3128",
            ),
            (
                "VINK_IDENTITY_RESEND_API_KEY_FILE",
                "/run/vink-resend/api-key",
            ),
            ("VINK_IDENTITY_GOOGLE_REALM", "test"),
        ]);
        assert!(with(&deployed).is_ok());
        for invalid in [
            ("VINK_IDENTITY_GOOGLE_REALM", ""),
            ("VINK_IDENTITY_GOOGLE_REALM", "unknown"),
            ("VINK_IDENTITY_RESEND_PROXY", ""),
            (
                "VINK_IDENTITY_GOOGLE_PROXY",
                "http://VINK-RESEND-EGRESS:3128/",
            ),
            (
                "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE",
                "/run/vink-resend/api-key",
            ),
        ] {
            let mut trial = deployed.clone();
            trial.push(invalid);
            assert!(with(&trial).is_err());
        }
        // An incomplete Resend group is its own problem, not a wrong transport for the realm.
        let mut incomplete = deployed.clone();
        incomplete.push(("VINK_IDENTITY_RESEND_FROM", ""));
        let error = with(&incomplete).unwrap_err().to_string();
        assert!(
            error.contains("VINK_IDENTITY_RESEND_FROM: missing"),
            "{error}"
        );
        assert!(!error.contains("GOOGLE_REALM"), "{error}");
        let mut local = full.to_vec();
        local.push(("VINK_IDENTITY_GOOGLE_REALM", "test"));
        let error = with(&local).unwrap_err().to_string();
        assert!(
            error.contains("GOOGLE_REALM: requires resend-api"),
            "{error}"
        );
        let configured = with(&full).unwrap();
        assert!(matches!(
            configured.authority,
            AuthorityChoice::Native {
                google: Some(_),
                ..
            }
        ));
        assert!(!format!("{configured:?}").contains("/run/secrets/google"));
        for (extra, expected) in [
            (
                &[("VINK_IDENTITY_GOOGLE_CLIENT_SECRET", "GOCSPX_DO_NOT_PRINT")][..],
                "not accepted",
            ),
            (
                &[("VINK_IDENTITY_GOOGLE_CLIENT_ID", "only-id")][..],
                "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE: missing",
            ),
            (
                &[
                    ("VINK_IDENTITY_AUTHORITY", "email-code"),
                    ("VINK_IDENTITY_GOOGLE_CLIENT_ID", "client"),
                    (
                        "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE",
                        "/run/secrets/google",
                    ),
                    (
                        "VINK_IDENTITY_GOOGLE_REDIRECT_URI",
                        "https://vink.example/api/v1/auth/google/callback",
                    ),
                ][..],
                "only valid with VINK_IDENTITY_AUTHORITY=native",
            ),
            (
                &[
                    ("VINK_IDENTITY_GOOGLE_CLIENT_ID", "client"),
                    (
                        "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE",
                        "/run/secrets/google",
                    ),
                    (
                        "VINK_IDENTITY_GOOGLE_REDIRECT_URI",
                        "http://vink.example/api/v1/auth/google/callback",
                    ),
                ][..],
                "redirect URI must use https://",
            ),
        ] {
            let error = with(extra).unwrap_err().to_string();
            assert!(error.contains(expected), "{extra:?}: {error}");
            assert!(!error.contains("GOCSPX_DO_NOT_PRINT"), "{error}");
        }
        #[cfg(not(feature = "google-fixture"))]
        {
            let mut pairs = full.to_vec();
            pairs.push((
                "VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL",
                "http://127.0.0.1:9999/token",
            ));
            pairs.push((
                "VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL",
                "http://127.0.0.1:9999/jwks",
            ));
            let err = with(&pairs).unwrap_err().to_string();
            assert!(err.contains("not available in default builds"), "{err}");
        }
        #[cfg(feature = "google-fixture")]
        {
            let fixture_pairs = [
                (
                    "VINK_IDENTITY_GOOGLE_CLIENT_ID",
                    "client.apps.googleusercontent.com",
                ),
                (
                    "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE",
                    "/run/secrets/google",
                ),
                (
                    "VINK_IDENTITY_GOOGLE_REDIRECT_URI",
                    "http://127.0.0.1:3000/api/v1/auth/google/callback",
                ),
                (
                    "VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL",
                    "http://127.0.0.1:9999/token",
                ),
                (
                    "VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL",
                    "http://127.0.0.1:9999/jwks",
                ),
            ];
            let cfg = with(&fixture_pairs).unwrap();
            assert!(cfg.google_fixture.is_some());
            let mut remote = fixture_pairs.to_vec();
            remote[3] = (
                "VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL",
                "http://evil.example/token",
            );
            assert!(with(&remote).unwrap_err().to_string().contains("loopback"));
            let mut proxied = fixture_pairs.to_vec();
            proxied.push(("VINK_IDENTITY_GOOGLE_PROXY", "http://127.0.0.1:3128"));
            assert!(
                with(&proxied)
                    .unwrap_err()
                    .to_string()
                    .contains("VINK_IDENTITY_GOOGLE_PROXY")
            );
            let without_google = fixture_pairs[3..].to_vec();
            assert!(
                with(&without_google)
                    .unwrap_err()
                    .to_string()
                    .contains("requires VINK_IDENTITY_GOOGLE_* settings")
            );
            // Real mail and a fake issuer never meet in one process.
            let mut real_mail = fixture_pairs.to_vec();
            real_mail.extend([
                ("VINK_IDENTITY_MAIL_TRANSPORT", "resend-api"),
                ("VINK_IDENTITY_LOCAL_OUTBOX", ""),
                ("VINK_IDENTITY_RESEND_API_KEY_FILE", "/run/secrets/resend"),
                ("VINK_IDENTITY_RESEND_FROM", "no-reply@vink.example"),
            ]);
            assert!(
                with(&real_mail)
                    .unwrap_err()
                    .to_string()
                    .contains("requires VINK_IDENTITY_AUTHORITY=native with local-outbox")
            );
            let missing_pair = fixture_pairs[..4].to_vec();
            assert!(
                with(&missing_pair)
                    .unwrap_err()
                    .to_string()
                    .contains("VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL: missing")
            );
        }
    }
}
