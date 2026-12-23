//! `vink-identity [serve|migrate|account …|sessions revoke …|maintenance prune|mail status]` — private Identity
//! server, its explicit migration command and operator commands.
//!
//! `serve` uses the runtime credential and never migrates; with the email-code authority it also
//! runs the mail delivery worker and an hourly retention prune. `migrate` uses only the migration
//! credential. Operator commands use the runtime credential; no contract operation disables an
//! account. Exit codes: 0 success, 1 runtime failure, 2 invalid configuration or usage.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Notify, watch};
use uuid::Uuid;
use vink_identity::accounts::{self, AccountChange, AccountStore, Retention};
use vink_identity::authority::Authority;
use vink_identity::config::{
    AuthorityChoice, MailChoice, MailConfig, MigrateConfig, OperatorConfig, ServeConfig,
};
use vink_identity::contract::SessionPurpose;
use vink_identity::delivery::{self, DeliveryPolicy, Worker};
use vink_identity::email_code::{Code, EmailAddress, Policy};
use vink_identity::external::{ExternalProvider, ProviderSubject};
use vink_identity::google::GoogleOidc;
use vink_identity::http::{IdentityState, router};
use vink_identity::mail::{LocalOutbox, Message, Purpose, Resend, Transport};
use vink_identity::outcome::ExternalIdentityUnlink;
use vink_identity::server::{self, SocketError};
use vink_identity::{persistence, runtime};

const USAGE: &str = "usage: vink-identity [serve|migrate]\n       vink-identity account disable <subject-uuid>\n       vink-identity account enable <subject-uuid>\n       vink-identity account unlink google <subject-uuid> <provider-subject>\n       vink-identity sessions revoke staff\n       vink-identity maintenance prune\n       vink-identity maintenance verified-email inventory|retire\n       vink-identity mail status\n       vink-identity mail test <address>";

/// How often `serve` prunes closed records.
const PRUNE_INTERVAL: Duration = Duration::from_secs(3600);

/// Operator command on an account, parsed before any configuration is read.
#[derive(Debug, PartialEq, Eq)]
enum AccountCommand {
    Disable(Uuid),
    Enable(Uuid),
    Unlink {
        provider: ExternalProvider,
        account: Uuid,
        subject: ProviderSubject,
    },
}

/// `sessions revoke staff`: close every open session of a purpose (#744 rollback/restore).
/// Only `staff` is accepted: closing every Product session is not an operator shortcut.
fn parse_sessions(args: &[String]) -> Result<SessionPurpose, String> {
    match args {
        [verb, purpose] if verb == "revoke" && purpose == "staff" => Ok(SessionPurpose::Staff),
        _ => Err("expected `revoke staff`".into()),
    }
}

fn parse_account(args: &[String]) -> Result<AccountCommand, String> {
    match args {
        [verb, raw_id] if verb == "disable" => Uuid::try_parse(raw_id)
            .map(AccountCommand::Disable)
            .map_err(|_| "expected `disable <subject-uuid>`".into()),
        [verb, raw_id] if verb == "enable" => Uuid::try_parse(raw_id)
            .map(AccountCommand::Enable)
            .map_err(|_| "expected `enable <subject-uuid>`".into()),
        [verb, raw_provider, raw_id, raw_sub] if verb == "unlink" => {
            let provider = ExternalProvider::parse(raw_provider)
                .ok_or_else(|| "expected `unlink google <subject-uuid> <provider-subject>`".to_string())?;
            let account = Uuid::try_parse(raw_id)
                .map_err(|_| "expected `unlink google <subject-uuid> <provider-subject>`".to_string())?;
            let subject = ProviderSubject::parse(raw_sub)
                .ok_or_else(|| "provider subject must be 1..=255 printable ASCII bytes".to_string())?;
            Ok(AccountCommand::Unlink {
                provider,
                account,
                subject,
            })
        }
        _ => Err(
            "expected `disable <subject-uuid>`, `enable <subject-uuid>`, or `unlink google <subject-uuid> <provider-subject>`"
                .into(),
        ),
    }
}

/// Operator commands that take no argument.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Maintenance {
    Prune,
    ReviewLegacyEmail {
        apply: bool,
    },
    MailStatus,
    /// Sends one transport-check message (no code) through the configured sender.
    MailTest(EmailAddress),
}

fn parse_maintenance(command: &str, args: &[String]) -> Result<Maintenance, String> {
    match (command, args.first().map(String::as_str), args.len()) {
        ("maintenance", Some("prune"), 1) => Ok(Maintenance::Prune),
        ("maintenance", Some("verified-email"), 2)
            if args[1] == "inventory" || args[1] == "retire" =>
        {
            Ok(Maintenance::ReviewLegacyEmail {
                apply: args[1] == "retire",
            })
        }
        ("mail", Some("status"), 1) => Ok(Maintenance::MailStatus),
        ("mail", Some("test"), 2) => EmailAddress::parse(&args[1])
            .map(Maintenance::MailTest)
            .ok_or_else(|| "`mail test` needs a mailbox address".into()),
        ("maintenance", ..) => Err(
            "expected `maintenance prune` or `maintenance verified-email inventory|retire`".into(),
        ),
        _ => Err("expected `mail status` or `mail test <address>`".into()),
    }
}

enum Loaded {
    Serve(ServeConfig),
    Migrate(MigrateConfig),
    Account(OperatorConfig, AccountCommand),
    RevokePurpose(OperatorConfig, SessionPurpose),
    Maintenance(OperatorConfig, Maintenance),
    MailTest(MailConfig, EmailAddress),
}

enum Failure {
    Usage(String),
    Runtime(String),
}

fn main() -> ExitCode {
    let command = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    let loaded = match command.as_str() {
        "serve" => ServeConfig::from_env().map(Loaded::Serve),
        "migrate" => MigrateConfig::from_env().map(Loaded::Migrate),
        "account" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            match parse_account(&args) {
                Ok(operation) => {
                    OperatorConfig::from_env().map(|config| Loaded::Account(config, operation))
                }
                Err(error) => {
                    eprintln!("vink-identity account: {error}\n{USAGE}");
                    return ExitCode::from(2);
                }
            }
        }
        "sessions" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            match parse_sessions(&args) {
                Ok(purpose) => {
                    OperatorConfig::from_env().map(|config| Loaded::RevokePurpose(config, purpose))
                }
                Err(error) => {
                    eprintln!("vink-identity sessions: {error}\n{USAGE}");
                    return ExitCode::from(2);
                }
            }
        }
        "maintenance" | "mail" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            match parse_maintenance(&command, &args) {
                Ok(Maintenance::MailTest(to)) => {
                    MailConfig::from_env().map(|config| Loaded::MailTest(config, to))
                }
                Ok(task) => {
                    OperatorConfig::from_env().map(|config| Loaded::Maintenance(config, task))
                }
                Err(error) => {
                    eprintln!("vink-identity {command}: {error}\n{USAGE}");
                    return ExitCode::from(2);
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("vink-identity: {error}");
            return ExitCode::from(2);
        }
    };
    runtime::init_tracing(match &loaded {
        Loaded::Serve(config) => config.log_format,
        Loaded::Migrate(config) => config.log_format,
        Loaded::Account(config, _)
        | Loaded::Maintenance(config, _)
        | Loaded::RevokePurpose(config, _) => config.log_format,
        Loaded::MailTest(config, _) => config.log_format,
    });
    let tokio = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(error) => {
            tracing::error!(%error, "cannot start async runtime");
            return ExitCode::FAILURE;
        }
    };
    let result = tokio.block_on(async {
        match loaded {
            Loaded::Serve(config) => serve(config).await,
            Loaded::Migrate(config) => migrate(&config).await,
            Loaded::Account(config, operation) => account(&config, operation).await,
            Loaded::RevokePurpose(config, purpose) => revoke_purpose(&config, purpose).await,
            Loaded::Maintenance(config, task) => maintenance(&config, task).await,
            Loaded::MailTest(config, to) => mail_test(&config, to).await,
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(message)) => {
            tracing::error!("{message}");
            ExitCode::from(2)
        }
        Err(Failure::Runtime(message)) => {
            tracing::error!("{message}");
            ExitCode::FAILURE
        }
    }
}

async fn migrate(config: &MigrateConfig) -> Result<(), Failure> {
    let pool = persistence::connect(&config.database_url)
        .await
        .map_err(|error| Failure::Runtime(format!("cannot connect to PostgreSQL: {error}")))?;
    let report = persistence::migrate(&pool)
        .await
        .map_err(|error| Failure::Runtime(format!("migration failed: {error}")))?;
    pool.close().await;
    tracing::info!(applied = ?report.applied, latest = report.latest, "identity migrations applied");
    Ok(())
}

async fn account(config: &OperatorConfig, command: AccountCommand) -> Result<(), Failure> {
    let pool = persistence::connect(&config.database_url)
        .await
        .map_err(|error| Failure::Runtime(format!("cannot connect to PostgreSQL: {error}")))?;
    match command {
        AccountCommand::Disable(id) | AccountCommand::Enable(id) => {
            let result = match command {
                AccountCommand::Disable(_) => accounts::disable_account(&pool, id).await,
                AccountCommand::Enable(_) => accounts::enable_account(&pool, id).await,
                AccountCommand::Unlink { .. } => unreachable!(),
            };
            pool.close().await;
            match result.map_err(|_| Failure::Runtime("account command failed".into()))? {
                AccountChange::Changed { sessions_revoked } => {
                    println!("{id}: changed; {sessions_revoked} session(s) revoked");
                }
                AccountChange::Unchanged => {
                    println!("{id}: already in that state; nothing changed");
                }
                AccountChange::UnknownAccount => {
                    return Err(Failure::Usage(format!("{id}: no such account")));
                }
            }
            Ok(())
        }
        AccountCommand::Unlink {
            provider,
            account,
            subject,
        } => {
            let result =
                accounts::unlink_external_identity(&pool, account, provider, &subject).await;
            pool.close().await;
            match result.map_err(|_| Failure::Runtime("account unlink failed".into()))? {
                ExternalIdentityUnlink::Unlinked {
                    audit_id,
                    sessions_revoked,
                    proofs_closed,
                } => {
                    println!(
                        "{account}: unlinked {} (audit {audit_id}); {sessions_revoked} product session(s) revoked; {proofs_closed} pending proof(s) closed",
                        provider.as_str()
                    );
                    Ok(())
                }
                ExternalIdentityUnlink::NotLinked => Err(Failure::Usage(format!(
                    "{account}: no matching {} link",
                    provider.as_str()
                ))),
            }
        }
    }
}

async fn revoke_purpose(config: &OperatorConfig, purpose: SessionPurpose) -> Result<(), Failure> {
    let pool = persistence::connect(&config.database_url)
        .await
        .map_err(|error| Failure::Runtime(format!("cannot connect to PostgreSQL: {error}")))?;
    let result = accounts::revoke_purpose(&pool, purpose).await;
    pool.close().await;
    let revoked = result.map_err(|_| Failure::Runtime("session revocation failed".into()))?;
    println!("{}: {revoked} open session(s) revoked", purpose.as_str());
    Ok(())
}

async fn maintenance(config: &OperatorConfig, task: Maintenance) -> Result<(), Failure> {
    let pool = persistence::connect(&config.database_url)
        .await
        .map_err(|error| Failure::Runtime(format!("cannot connect to PostgreSQL: {error}")))?;
    let result = match task {
        Maintenance::Prune => accounts::prune(&pool, Retention::default())
            .await
            .map(|pruned| {
                println!(
                    "pruned {} expired challenge(s) with their deliveries, {} closed session(s), {} external sign-in(s) and closed {} expired proof(s)",
                    pruned.challenges,
                    pruned.sessions,
                    pruned.external_sign_ins,
                    pruned.external_proofs_closed
                );
            })
            .map_err(|_| Failure::Runtime("prune failed".into())),
        Maintenance::ReviewLegacyEmail { apply } => {
            accounts::review_legacy_email_accounts(&pool, apply)
                .await
                .map(|(examined, invalid)| {
                    println!("examined={examined} invalid={invalid} apply={apply}")
                })
                .map_err(|_| Failure::Runtime("legacy email review failed".into()))
        }
        Maintenance::MailStatus => delivery::backlog(&pool)
            .await
            .map(|queue| {
                println!(
                    "pending {}; oldest pending {}; failed in the last hour {}",
                    queue.pending,
                    queue
                        .oldest_pending_seconds
                        .map_or("-".into(), |s| format!("{s} s")),
                    queue.failed_last_hour
                );
            })
            .map_err(|_| Failure::Runtime("cannot read the mail queue".into())),
        Maintenance::MailTest(_) => Err(Failure::Usage("mail test takes no database".into())),
    };
    pool.close().await;
    result
}

/// `vink-identity mail test <address>`: one transport-check message through exactly the sender
/// `serve` would use, outside the outbox. Proves egress, DNS, TLS, credential and sender domain;
/// the relay accepting it is not proof that it reached the inbox.
async fn mail_test(config: &MailConfig, to: EmailAddress) -> Result<(), Failure> {
    let sender = transport(&config.mail)?;
    let message = Message {
        delivery: Uuid::now_v7(),
        to,
        code: Code::parse("000000").expect("six digits"),
        purpose: Purpose::TransportCheck,
        expires_at: time::OffsetDateTime::now_utc(),
    };
    match sender.send(&message).await {
        Ok(()) => {
            println!(
                "accepted by {} (message {}); check the mailbox — acceptance is not delivery",
                sender.label(),
                message.delivery.simple()
            );
            Ok(())
        }
        Err(failure) => Err(Failure::Runtime(format!(
            "mail test failed: {}{}",
            failure.label(),
            failure
                .status()
                .map_or(String::new(), |status| format!(" (HTTP {status})"))
        ))),
    }
}

/// Builds the transport the worker uses. Only what needs no network is checked here.
fn transport(mail: &MailChoice) -> Result<Transport, Failure> {
    match mail {
        MailChoice::LocalOutbox(dir) => {
            let outbox = LocalOutbox::open(dir).map_err(|message| {
                Failure::Usage(format!("VINK_IDENTITY_LOCAL_OUTBOX: {message}"))
            })?;
            tracing::warn!(
                "email-code authority with the local outbox: codes are files on this machine; \
                 this is not production mail"
            );
            Ok(Arc::new(outbox))
        }
        MailChoice::Resend(settings) => {
            let resend = Resend::new(settings.clone())
                .map_err(|message| Failure::Usage(format!("VINK_IDENTITY_RESEND_*: {message}")))?;
            tracing::info!("email-code authority uses the Resend API");
            Ok(Arc::new(resend))
        }
    }
}

async fn serve(config: ServeConfig) -> Result<(), Failure> {
    let pool = persistence::lazy_pool(&config.database_url).map_err(|error| {
        Failure::Usage(format!("VINK_IDENTITY_DATABASE_URL is not usable: {error}"))
    })?;
    let (listener, bound) = server::bind(&config.socket).map_err(|error| match error {
        SocketError::Unsuitable(message) => {
            Failure::Usage(format!("VINK_IDENTITY_SOCKET: {message}"))
        }
        SocketError::Unavailable(message) => Failure::Runtime(message),
    })?;
    if config.caller_uid.is_none() {
        tracing::warn!(
            "VINK_IDENTITY_CALLER_UID is not set: every contract call is refused and readiness stays not_ready"
        );
    }
    let (stop, stopped) = watch::channel(false);
    let stop = Arc::new(stop);
    let mut background = tokio::task::JoinSet::new();
    let (authority, label, mail) = match &config.authority {
        AuthorityChoice::NotConfigured => (Authority::not_configured(), "not_configured", None),
        AuthorityChoice::Password => {
            let wake = Arc::new(Notify::new());
            background.spawn(prune_periodically(pool.clone(), stopped.clone()));
            (
                Authority::new_password(AccountStore::new(pool.clone(), Policy::default(), wake)),
                "password",
                None,
            )
        }
        AuthorityChoice::EmailCode {
            mail,
            global_challenge_limit,
        } => {
            let transport = transport(mail)?;
            let mut policy = Policy::default();
            if let Some(limit) = global_challenge_limit {
                policy.max_challenges_globally = *limit;
            }
            let wake = Arc::new(Notify::new());
            let worker = Worker::new(
                pool.clone(),
                transport,
                DeliveryPolicy::default(),
                wake.clone(),
            );
            background.spawn(worker.run(stopped.clone()));
            background.spawn(prune_periodically(pool.clone(), stopped.clone()));
            (
                Authority::new_email_code(AccountStore::new(pool.clone(), policy, wake)),
                "email_code",
                Some(mail.label()),
            )
        }
        AuthorityChoice::Native {
            mail,
            global_challenge_limit,
            google,
        } => {
            let transport = transport(mail)?;
            let google_oidc = match google {
                Some(settings) => {
                    #[cfg(feature = "google-fixture")]
                    let built = if let Some(fixture) = &config.google_fixture {
                        tracing::warn!(
                            "google oidc uses loopback fixture issuer (google-fixture build only)"
                        );
                        GoogleOidc::for_fixture_issuer(
                            settings.clone(),
                            fixture.token_url.clone(),
                            fixture.jwks_url.clone(),
                            vink_identity::google::GOOGLE_IO_BUDGET,
                            vink_identity::google::GOOGLE_MAX_CONCURRENCY,
                            Arc::new(std::time::SystemTime::now),
                        )
                    } else {
                        GoogleOidc::new(settings.clone())
                    };
                    #[cfg(not(feature = "google-fixture"))]
                    let built = GoogleOidc::new(settings.clone());
                    Some(built.map_err(|message| {
                        Failure::Usage(format!("VINK_IDENTITY_GOOGLE_*: {message}"))
                    })?)
                }
                None => None,
            };
            let mut policy = Policy::default();
            if let Some(limit) = global_challenge_limit {
                policy.max_challenges_globally = *limit;
            }
            let wake = Arc::new(Notify::new());
            let worker = Worker::new(
                pool.clone(),
                transport,
                DeliveryPolicy::default(),
                wake.clone(),
            );
            background.spawn(worker.run(stopped.clone()));
            background.spawn(prune_periodically(pool.clone(), stopped.clone()));
            let mut authority = Authority::new_native(
                AccountStore::new(pool.clone(), policy, wake),
                vink_identity::authority::MethodCapabilities {
                    email_code: true,
                    password: true,
                },
            );
            if let Some(oidc) = google_oidc {
                authority = authority.with_google(oidc);
                tracing::info!("google oidc sign-in enabled");
            }
            (authority, "native", Some(mail.label()))
        }
    };
    tracing::info!(
        socket = %config.socket.display(),
        caller_uid = ?config.caller_uid,
        authority = label,
        mail_transport = mail.unwrap_or("not_configured"),
        production_authentication = match mail {
            Some("resend_api") => "not_accepted",
            _ => "not_implemented",
        },
        "vink-identity listening"
    );
    let mut state = IdentityState::new(pool.clone(), authority, config.caller_uid);
    if let Some(label) = mail {
        state = state.with_mail_transport(label);
    }
    let signal = {
        let stop = stop.clone();
        async move {
            runtime::shutdown_signal().await;
            let _ = stop.send(true);
        }
    };
    server::serve(listener, bound, router(state), signal).await;
    let _ = stop.send(true);
    // The worker finishes the batch in flight (each send is bounded); anything unfinished is
    // retried after its lease by the next process.
    let drained = tokio::time::timeout(DeliveryPolicy::default().lease, async {
        while background.join_next().await.is_some() {}
    })
    .await;
    if drained.is_err() {
        tracing::warn!(
            "background tasks did not stop in time; unfinished deliveries will be retried"
        );
    }
    pool.close().await;
    tracing::info!("vink-identity stopped");
    Ok(())
}

/// Deletes closed records every [`PRUNE_INTERVAL`] (first run after one interval).
async fn prune_periodically(pool: sqlx::PgPool, mut stopped: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            () = tokio::time::sleep(PRUNE_INTERVAL) => {}
            _ = stopped.changed() => return,
        }
        match accounts::prune(&pool, Retention::default()).await {
            Ok(pruned) => tracing::info!(
                challenges = pruned.challenges,
                sessions = pruned.sessions,
                external_sign_ins = pruned.external_sign_ins,
                external_proofs_closed = pruned.external_proofs_closed,
                "retention prune"
            ),
            Err(_) => tracing::warn!("retention prune could not reach the database"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn session_revocation_arguments_are_exact() {
        assert_eq!(
            parse_sessions(&args(&["revoke", "staff"])),
            Ok(SessionPurpose::Staff)
        );
        for bad in [
            &[][..],
            &["revoke"][..],
            &["revoke", "product"][..],
            &["revoke", "Staff"][..],
            &["revoke", "staff", "now"][..],
            &["list", "staff"][..],
        ] {
            assert!(parse_sessions(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn maintenance_arguments_are_exact() {
        assert_eq!(
            parse_maintenance("maintenance", &args(&["prune"])),
            Ok(Maintenance::Prune)
        );
        assert_eq!(
            parse_maintenance("mail", &args(&["status"])),
            Ok(Maintenance::MailStatus)
        );
        for (command, bad) in [
            ("maintenance", &[][..]),
            ("maintenance", &["prune", "now"][..]),
            ("maintenance", &["vacuum"][..]),
            ("mail", &["retry"][..]),
            ("mail", &["test"][..]),
            ("mail", &["test", "not-an-address"][..]),
        ] {
            assert!(parse_maintenance(command, &args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn account_arguments_are_validated_before_any_configuration() {
        let id = "01890a5d-ac96-774b-bcce-b302099a8057";
        let uuid = Uuid::try_parse(id).unwrap();
        assert_eq!(
            parse_account(&args(&["disable", id])),
            Ok(AccountCommand::Disable(uuid))
        );
        assert_eq!(
            parse_account(&args(&["enable", id])),
            Ok(AccountCommand::Enable(uuid))
        );
        assert_eq!(
            parse_account(&args(&["unlink", "google", id, "109876543210"])),
            Ok(AccountCommand::Unlink {
                provider: ExternalProvider::Google,
                account: uuid,
                subject: ProviderSubject::parse("109876543210").unwrap(),
            })
        );
        for bad in [
            &[][..],
            &["disable"][..],
            &["disable", "an@example.vn"][..],
            &["disable", id, "extra"][..],
            &["delete", id][..],
            &["unlink"][..],
            &["unlink", "google", id][..],
            &["unlink", "github", id, "109876543210"][..],
            &["unlink", "google", "not-a-uuid", "109876543210"][..],
            &["unlink", "google", id, ""][..],
            &["unlink", "google", id, "bad sub"][..],
            &["unlink", "google", id, "109876543210", "extra"][..],
        ] {
            assert!(parse_account(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
