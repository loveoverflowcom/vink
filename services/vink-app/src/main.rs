//! `vink-app [serve|migrate|dev-seed|moderator …]` — HTTP/SSR server and explicit database commands.
//!
//! `serve`, `dev-seed` and `moderator` use the runtime credential (`DATABASE_URL`); `migrate` uses
//! only the migration credential (`VINK_MIGRATE_DATABASE_URL`). `moderator appoint|renew|revoke|list` is
//! the operator's only way to give or take comment-moderation authority; no HTTP route does it.
//! `principal suspend|reinstate|list` likewise is the only way to suspend a principal (D-05/S-03
//! spike). `bot create|rename|bio|avatar|list` is the only way to create a bot account and to edit
//! its profile (`cli/bot.rs`, #1278). `tag list|history|create|create-child|rename|describe|alias|retire|merge` is the only
//! way to change the curated tag catalog (TAG-PR-03, #97 CHOICE-02 A; Taxonomy V2 #736), and
//! `tag overrides|override` the only way to add, exclude or clear a child theme on one public
//! revision (`cli/tag.rs`); each change names the version the operator last read and is audited
//! in the same transaction. `outbox status|dead|requeue` is the
//! operator's view of the discussion outbox (DISC-04): queue health, dead letters, and the only way
//! to requeue one (audited, dead letters only; never through HTTP). `notifications
//! status|activate|deactivate|dead|requeue|replay` is the operator's view of the Notifications v1
//! outbox (#346): the audited activation cutover, relay health, dead letters, requeue and replay. Exit codes: 0 success, 1 runtime
//! failure, 2 invalid configuration or usage, or a catalog or override change that was refused or
//! conflicted (nothing written).

#[path = "cli/bot.rs"]
mod bot_cli;
#[path = "cli/sketch.rs"]
mod sketch_cli;
#[path = "cli/tag.rs"]
mod tag_cli;

use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

use vink_app::application::Vink;
use vink_app::application::post_review::{
    RequestReview, ReviewAuthority, ReviewResult, ReviewWrite,
};
use vink_app::config::{Config, MigrateConfig, Profile};
use vink_app::domain::discussion::admission::PostReviewFinding;
use vink_app::domain::discussion::lifecycle::ModerationVersion;
use vink_app::domain::discussion::moderation::GrantNote;
use vink_app::domain::ids::CommentId;
use vink_app::domain::ids::PrincipalId;
use vink_app::domain::principal::SuspensionReason;
use vink_app::http::{AppState, StaffEntrance, router};
use vink_app::persistence::{self, PgStore, lazy_pool};
use vink_app::{dev_seed, identity, runtime};

const USAGE: &str = "usage: vink-app [serve|serve-api|migrate|dev-seed]\n       vink-app migrate --open-live <note>\n       vink-app admin add <principal-uuid> [<reason>]\n       vink-app admin remove <principal-uuid> [<reason>]\n       vink-app admin list\n       vink-app moderator appoint|renew <principal-uuid> <RFC3339|never> <note>\n       vink-app moderator revoke <principal-uuid>\n       vink-app moderator list\n       vink-app principal suspend <principal-uuid> <reason>\n       vink-app principal reinstate <principal-uuid>\n       vink-app principal list|backfill-handles\n       vink-app bot create <subject-uuid> <pen-name>\n       vink-app bot rename <principal-uuid> <pen-name>\n       vink-app bot bio <principal-uuid> [<bio>]\n       vink-app bot avatar <principal-uuid> <avatar-id|none>\n       vink-app bot list\n       vink-app sketch list\n       vink-app sketch import <file.json> --admin|--moderator <uuid>\n       vink-app sketch publish <id> <revision> <digest> --admin <uuid> --replaces none|<revision>|withdrawn:<revision>\n       vink-app sketch withdraw <id> --current <revision> --admin|--moderator <uuid> --reason <reason>\n       vink-app sketch-tag list\n       vink-app sketch-tag create <label> --admin <uuid>\n       vink-app sketch-tag rename <id> <label> --admin <uuid>\n       vink-app sketch-tag retire <id> --admin <uuid>\n       vink-app tag list\n       vink-app tag history [<limit>]\n       vink-app tag create <catalog-version> <form|theme> <label>\n       vink-app tag create-child <catalog-version> <parent-uuid> <label>\n       vink-app tag rename <catalog-version> <tag-uuid> <label>\n       vink-app tag describe <catalog-version> <tag-uuid> [<description>]\n       vink-app tag alias <catalog-version> <tag-uuid> <label>\n       vink-app tag retire <catalog-version> <tag-uuid> [<successor-uuid>]\n       vink-app tag merge <catalog-version> <source-uuid> <target-uuid>\n       vink-app tag overrides <work-uuid> <revision-uuid>\n       vink-app tag override add|exclude|clear <override-version> <work-uuid> <revision-uuid> <tag-uuid> <reason>\n       vink-app outbox status\n       vink-app outbox dead [<limit>]\n       vink-app outbox requeue <event-uuid> <consumer> <note>\n       vink-app notifications status\n       vink-app notifications activate|deactivate <note>\n       vink-app notifications dead [<limit>]\n       vink-app notifications requeue <event-uuid> <note>\n       vink-app notifications replay <since-rfc3339> <note>\n       vink-app reputation status\n       vink-app reputation activate|deactivate <note>\n       vink-app reputation backfill dry-run|apply\n       vink-app reputation recover dry-run|apply\n       vink-app reputation coverage\n       vink-app reputation reconcile check|fix\n       vink-app reputation correct dry-run|apply <key> <impact|contribution|pair>:<uuid>:<uuid> <note>\n       vink-app post-review request|result|status|pending\n       vink-app maintenance prune\n       vink-app recovery status|close <note>|export <file>|reapply <file> <note>\n       vink-app recovery open live|reapplied <note>|open physical <end-lsn> <note>";

#[derive(Debug, PartialEq, Eq)]
enum AdminCommand {
    Add(PrincipalId, Option<String>),
    Remove(PrincipalId, Option<String>),
    List,
}

fn parse_admin(args: &[String]) -> Result<AdminCommand, String> {
    let principal = |raw: Option<&String>| {
        raw.and_then(|raw| PrincipalId::parse(raw))
            .ok_or_else(|| "expected a principal UUID".to_string())
    };
    match args.first().map(String::as_str) {
        Some("add") if args.len() >= 2 => {
            let reason = if args.len() > 2 {
                Some(args[2..].join(" "))
            } else {
                None
            };
            Ok(AdminCommand::Add(principal(args.get(1))?, reason))
        }
        Some("remove") if args.len() >= 2 => {
            let reason = if args.len() > 2 {
                Some(args[2..].join(" "))
            } else {
                None
            };
            Ok(AdminCommand::Remove(principal(args.get(1))?, reason))
        }
        Some("list") if args.len() == 1 => Ok(AdminCommand::List),
        _ => Err(
            "expected `add <principal> [<reason>]`, `remove <principal> [<reason>]` or `list`"
                .into(),
        ),
    }
}

/// Operator command on the discussion outbox, parsed before any configuration is read.
#[derive(Debug, PartialEq, Eq)]
enum OutboxCommand {
    Status,
    Dead(i64),
    Requeue {
        event: uuid::Uuid,
        consumer: String,
        note: String,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum PostReviewCommand {
    Request(RequestReview),
    Result(ReviewResult),
    Status,
    Pending,
}

fn parse_post_review(args: &[String]) -> Result<PostReviewCommand, String> {
    let id = |index: usize| {
        args.get(index)
            .and_then(|s| uuid::Uuid::parse_str(s).ok())
            .ok_or_else(|| "expected UUID".to_string())
    };
    let note = || {
        GrantNote::parse(&args.get(4..).unwrap_or_default().join(" ")).ok_or_else(|| {
            "note must name operator and reason (one line, 1..200 characters)".to_string()
        })
    };
    match args.first().map(String::as_str) {
        Some("status") if args.len() == 1 => Ok(PostReviewCommand::Status),
        Some("pending") if args.len() == 1 => Ok(PostReviewCommand::Pending),
        Some("request") if args.len() >= 5 => Ok(PostReviewCommand::Request(RequestReview {
            comment: CommentId::from_uuid(id(1)?),
            expected: args[2].parse().ok().and_then(ModerationVersion::new).ok_or("expected moderation version >=1")?,
            key: id(3)?, note: note()?,
        })),
        Some("result") if args.len() >= 5 => Ok(PostReviewCommand::Result(ReviewResult {
            ticket: id(1)?, key: id(2)?,
            finding: match args[3].as_str() { "clear" => PostReviewFinding::Clear, "flagged" => PostReviewFinding::Flagged, "unresolved" => PostReviewFinding::Unresolved, _ => return Err("expected clear|flagged|unresolved".into()) },
            note: note()?,
        })),
        _ => Err("post-review request <comment> <version> <request-key-uuid> <operator-and-reason> | result <ticket> <result-key-uuid> <clear|flagged|unresolved> <operator-and-reason> | status | pending".into()),
    }
}

fn parse_outbox(args: &[String]) -> Result<OutboxCommand, String> {
    match args.first().map(String::as_str) {
        Some("status") if args.len() == 1 => Ok(OutboxCommand::Status),
        Some("dead") if args.len() <= 2 => {
            let limit = match args.get(1) {
                None => DEFAULT_HISTORY,
                Some(raw) => raw
                    .parse::<i64>()
                    .ok()
                    .filter(|n| (1..=1_000).contains(n))
                    .ok_or_else(|| "expected a limit between 1 and 1000".to_string())?,
            };
            Ok(OutboxCommand::Dead(limit))
        }
        Some("requeue") if args.len() >= 4 => {
            let event = uuid::Uuid::parse_str(&args[1])
                .map_err(|_| "expected an event UUID".to_string())?;
            let note = args[3..].join(" ");
            if note.trim().is_empty() || note.chars().count() > 500 {
                return Err("expected a note of 1 to 500 characters".into());
            }
            Ok(OutboxCommand::Requeue {
                event,
                consumer: args[2].clone(),
                note,
            })
        }
        _ => {
            Err("expected `status`, `dead [<limit>]` or `requeue <event> <consumer> <note>`".into())
        }
    }
}

/// Operator command on the Notifications v1 outbox (#346), parsed before any configuration.
#[derive(Debug, PartialEq, Eq)]
enum NotificationsCommand {
    Status,
    Activate(bool, String),
    Dead(i64),
    Requeue(uuid::Uuid, String),
    Replay(time::OffsetDateTime, String),
}

fn operator_note(words: &[String]) -> Result<String, String> {
    let note = words.join(" ");
    if note.trim().is_empty() || note.chars().count() > 500 || note.contains('\n') {
        return Err(
            "expected a one-line note of 1 to 500 characters naming operator and reason".into(),
        );
    }
    Ok(note)
}

fn parse_notifications(args: &[String]) -> Result<NotificationsCommand, String> {
    match args.first().map(String::as_str) {
        Some("status") if args.len() == 1 => Ok(NotificationsCommand::Status),
        Some(verb @ ("activate" | "deactivate")) if args.len() >= 2 => Ok(
            NotificationsCommand::Activate(verb == "activate", operator_note(&args[1..])?),
        ),
        Some("dead") if args.len() <= 2 => {
            let limit = match args.get(1) {
                None => DEFAULT_HISTORY,
                Some(raw) => raw
                    .parse::<i64>()
                    .ok()
                    .filter(|n| (1..=1_000).contains(n))
                    .ok_or_else(|| "expected a limit between 1 and 1000".to_string())?,
            };
            Ok(NotificationsCommand::Dead(limit))
        }
        Some("requeue") if args.len() >= 3 => Ok(NotificationsCommand::Requeue(
            uuid::Uuid::parse_str(&args[1]).map_err(|_| "expected an event UUID".to_string())?,
            operator_note(&args[2..])?,
        )),
        Some("replay") if args.len() >= 3 => Ok(NotificationsCommand::Replay(
            time::OffsetDateTime::parse(&args[1], &time::format_description::well_known::Rfc3339)
                .map_err(|_| "expected an RFC 3339 instant".to_string())?,
            operator_note(&args[2..])?,
        )),
        _ => Err("expected `status`, `activate|deactivate <note>`, `dead [<limit>]`, `requeue <event> <note>` or `replay <since-rfc3339> <note>`".into()),
    }
}

/// Operator command on the restore fence (#691 AC-06), parsed before any configuration.
#[derive(Debug, PartialEq, Eq)]
enum RecoveryCommand {
    Status,
    Close(String),
    Export(std::path::PathBuf),
    Reapply(std::path::PathBuf, String),
    Open(persistence::recovery::Evidence, String),
    OpenLive(String),
}

fn parse_recovery(args: &[String]) -> Result<RecoveryCommand, String> {
    use persistence::recovery::Evidence;
    match args.first().map(String::as_str) {
        Some("status") if args.len() == 1 => Ok(RecoveryCommand::Status),
        Some("close") if args.len() >= 2 => Ok(RecoveryCommand::Close(operator_note(&args[1..])?)),
        Some("export") if args.len() == 2 => Ok(RecoveryCommand::Export(args[1].clone().into())),
        Some("reapply") if args.len() >= 3 => Ok(RecoveryCommand::Reapply(
            args[1].clone().into(),
            operator_note(&args[2..])?,
        )),
        Some("open") if args.len() >= 3 && args[1] == "live" => {
            Ok(RecoveryCommand::OpenLive(operator_note(&args[2..])?))
        }
        Some("open") if args.len() >= 3 && args[1] == "reapplied" => Ok(RecoveryCommand::Open(
            Evidence::Reapplied,
            operator_note(&args[2..])?,
        )),
        Some("open") if args.len() >= 4 && args[1] == "physical" => Ok(RecoveryCommand::Open(
            Evidence::Physical {
                end_lsn: args[2].clone(),
            },
            operator_note(&args[3..])?,
        )),
        _ => Err("expected `status`, `close <note>`, `export <file>`, `reapply <file> <note>`, `open live <note>`, `open reapplied <note>` or `open physical <end-lsn> <note>`".into()),
    }
}

/// Operator command on the Ấn outbox (#645), parsed before any configuration.
#[derive(Debug, PartialEq, Eq)]
enum ReputationCommand {
    Status,
    Activate(bool, String),
    Backfill(bool),
    Recover(bool),
    Coverage,
    Reconcile(bool),
    Correct {
        apply: bool,
        key: String,
        scope: vink_app::persistence::reputation_projection::CorrectionScope,
        note: String,
    },
}

fn parse_reputation(args: &[String]) -> Result<ReputationCommand, String> {
    match args.first().map(String::as_str) {
        Some("status") if args.len() == 1 => Ok(ReputationCommand::Status),
        Some(verb @ ("activate" | "deactivate")) if args.len() >= 2 => Ok(
            ReputationCommand::Activate(verb == "activate", operator_note(&args[1..])?),
        ),
        Some("coverage") if args.len() == 1 => Ok(ReputationCommand::Coverage),
        Some("recover") if args.len() == 2 => match args[1].as_str() {
            "dry-run" => Ok(ReputationCommand::Recover(false)),
            "apply" => Ok(ReputationCommand::Recover(true)),
            _ => Err("expected recover dry-run|apply".into()),
        },
        Some("backfill") if args.len() == 2 => match args[1].as_str() {
            "dry-run" => Ok(ReputationCommand::Backfill(false)),
            "apply" => Ok(ReputationCommand::Backfill(true)),
            _ => Err("expected `backfill dry-run|apply`".into()),
        },
        Some("reconcile") if args.len() == 2 => match args[1].as_str() {
            "check" => Ok(ReputationCommand::Reconcile(false)),
            "fix" => Ok(ReputationCommand::Reconcile(true)),
            _ => Err("expected `reconcile check|fix`".into()),
        },
        Some("correct") if args.len() >= 5 => {
            let apply = match args[1].as_str() {
                "dry-run" => false,
                "apply" => true,
                _ => return Err("expected `correct dry-run|apply ...`".into()),
            };
            let key = args[2].clone();
            if key.is_empty() || key.chars().count() > 100 || key.chars().any(char::is_control) {
                return Err("expected an idempotency key of 1 to 100 characters".into());
            }
            let scope =
                vink_app::persistence::reputation_projection::CorrectionScope::parse(&args[3])
                    .ok_or_else(|| {
                        "expected a scope `impact|contribution|pair:<uuid>:<uuid>`".to_string()
                    })?;
            Ok(ReputationCommand::Correct {
                apply,
                key,
                scope,
                note: operator_note(&args[4..])?,
            })
        }
        _ => Err("expected `status`, `activate|deactivate <note>`, `backfill dry-run|apply`, `recover dry-run|apply`, `coverage`, `reconcile check|fix` or `correct dry-run|apply <key> <scope> <note>`".into()),
    }
}

/// Default number of rows `tag history`, `outbox dead` and `notifications dead` print.
const DEFAULT_HISTORY: i64 = 50;

/// Operator command on whole-Vink Moderator appointments, parsed before any configuration is read.
#[derive(Debug, PartialEq, Eq)]
enum ModeratorCommand {
    Appoint(PrincipalId, GrantNote, Option<time::OffsetDateTime>),
    Renew(PrincipalId, GrantNote, Option<time::OffsetDateTime>),
    Revoke(PrincipalId),
    List,
}

fn parse_moderator(args: &[String]) -> Result<ModeratorCommand, String> {
    let principal = |raw: Option<&String>| {
        raw.and_then(|raw| PrincipalId::parse(raw))
            .ok_or_else(|| "expected a principal UUID".to_string())
    };
    match args.first().map(String::as_str) {
        Some(verb @ ("appoint" | "renew")) => {
            let expiry = match args.get(2).map(String::as_str) {
                Some("never") => None,
                Some(raw) => Some(time::OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339)
                    .map_err(|_| "expected RFC3339 or never")?),
                None => return Err("missing expiry or never".into()),
            };
            if expiry.is_some_and(|at| at <= time::OffsetDateTime::now_utc()) {
                return Err("expiry must be in the future".into());
            }
            let note = GrantNote::parse(&args.get(3..).unwrap_or_default().join(" "))
                .ok_or("expected a one-line appointment note of at most 200 characters")?;
            let id = principal(args.get(1))?;
            Ok(if verb == "appoint" { ModeratorCommand::Appoint(id, note, expiry) }
               else { ModeratorCommand::Renew(id, note, expiry) })
        }
        Some("revoke") if args.len() == 2 => Ok(ModeratorCommand::Revoke(principal(args.get(1))?)),
        Some("list") if args.len() == 1 => Ok(ModeratorCommand::List),
        _ => Err("expected `appoint|renew <principal> <RFC3339|never> <note>`, `revoke <principal>` or `list`".into()),
    }
}

/// Operator command on principal suspensions, parsed before any configuration is read.
#[derive(Debug, PartialEq, Eq)]
enum PrincipalCommand {
    BackfillHandles,
    Suspend(PrincipalId, SuspensionReason),
    Reinstate(PrincipalId),
    List,
}

fn parse_principal(args: &[String]) -> Result<PrincipalCommand, String> {
    let principal = |raw: Option<&String>| {
        raw.and_then(|raw| PrincipalId::parse(raw))
            .ok_or_else(|| "expected a principal UUID".to_string())
    };
    match args.first().map(String::as_str) {
        Some("backfill-handles") if args.len() == 1 => Ok(PrincipalCommand::BackfillHandles),
        Some("suspend") => {
            let reason = SuspensionReason::parse(&args.get(2..).unwrap_or_default().join(" "))
                .ok_or("suspend needs a one-line reason of at most 200 characters")?;
            Ok(PrincipalCommand::Suspend(principal(args.get(1))?, reason))
        }
        Some("reinstate") if args.len() == 2 => {
            Ok(PrincipalCommand::Reinstate(principal(args.get(1))?))
        }
        Some("list") if args.len() == 1 => Ok(PrincipalCommand::List),
        _ => {
            Err("expected `suspend <principal> <reason>`, `reinstate <principal>` or `list`".into())
        }
    }
}

enum Loaded {
    // Boxed: the App configuration is much larger than the migration one.
    App(Box<Config>),
    Migrate(MigrateConfig),
}

fn main() -> ExitCode {
    let command = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    if !matches!(
        command.as_str(),
        "serve"
            | "serve-api"
            | "migrate"
            | "dev-seed"
            | "admin"
            | "moderator"
            | "principal"
            | "bot"
            | "sketch"
            | "sketch-tag"
            | "tag"
            | "outbox"
            | "notifications"
            | "reputation"
            | "post-review"
            | "maintenance"
            | "recovery"
    ) {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let admin_command = if command == "admin" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match parse_admin(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app admin: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let moderator_command = if command == "moderator" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match parse_moderator(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app moderator: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let principal_command = if command == "principal" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match parse_principal(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app principal: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let bot_command = if command == "bot" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match bot_cli::parse(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app bot: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let sketch_command = if matches!(command.as_str(), "sketch" | "sketch-tag") {
        let args: Vec<_> = std::env::args().skip(2).collect();
        match sketch_cli::parse(&command, &args) {
            Ok(value) => Some(value),
            Err(e) => {
                eprintln!("vink-app {command}: {e}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let tag_command = if command == "tag" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match tag_cli::parse(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app tag: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let outbox_command = if command == "outbox" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match parse_outbox(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app outbox: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let notifications_command = if command == "notifications" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match parse_notifications(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app notifications: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let reputation_command = if command == "reputation" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match parse_reputation(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app reputation: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let post_review_command = if command == "post-review" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match parse_post_review(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let recovery_command = if command == "recovery" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match parse_recovery(&args) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                eprintln!("vink-app recovery: {error}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    // The release controller migrating the database in service attests it as the live source
    // (#691 AC-06): a populated database the fence migration left closed opens once.
    let open_live = if command == "migrate" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        match args.split_first() {
            None => None,
            Some((flag, note)) if flag == "--open-live" && !note.is_empty() => {
                match operator_note(note) {
                    Ok(note) => Some(note),
                    Err(error) => {
                        eprintln!("vink-app migrate: {error}\n{USAGE}");
                        return ExitCode::from(2);
                    }
                }
            }
            Some(_) => {
                eprintln!(
                    "vink-app migrate: expected no argument or `--open-live <note>`\n{USAGE}"
                );
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    if command == "maintenance" {
        let args: Vec<String> = std::env::args().skip(2).collect();
        if args != ["prune"] {
            eprintln!("vink-app maintenance: expected `maintenance prune`\n{USAGE}");
            return ExitCode::from(2);
        }
    }
    let loaded = match command.as_str() {
        "migrate" => MigrateConfig::from_env().map(Loaded::Migrate),
        _ => Config::from_env().map(|config| Loaded::App(Box::new(config))),
    };
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("vink-app: {error}");
            return ExitCode::from(2);
        }
    };
    runtime::init_tracing(match &loaded {
        Loaded::App(config) => config.log_format,
        Loaded::Migrate(config) => config.log_format,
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
            Loaded::Migrate(config) => migrate(&config, open_live).await,
            Loaded::App(config) if command == "dev-seed" => seed(&config).await,
            Loaded::App(config) if command == "maintenance" => maintenance(&config).await,
            Loaded::App(config) if let Some(operation) = admin_command => {
                admin(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = moderator_command => {
                moderator(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = principal_command => {
                principal(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = bot_command => {
                bot_cli::run(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = sketch_command => {
                sketch_cli::run(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = tag_command => {
                tag_cli::run(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = outbox_command => {
                outbox(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = notifications_command => {
                notifications(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = reputation_command => {
                reputation(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = post_review_command => {
                post_review(&config, operation).await
            }
            Loaded::App(config) if let Some(operation) = recovery_command => {
                recovery(&config, operation).await
            }
            Loaded::App(config) => serve(*config, command == "serve-api").await,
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

enum Failure {
    Usage(String),
    Runtime(String),
}

async fn connect(database_url: &str, command: &'static str) -> Result<sqlx::PgPool, Failure> {
    persistence::connect(database_url, command)
        .await
        .map_err(|error| Failure::Runtime(format!("cannot connect to PostgreSQL: {error}")))
}

async fn migrate(config: &MigrateConfig, open_live: Option<String>) -> Result<(), Failure> {
    let pool = connect(&config.database_url, "vink-app migrate").await?;
    let report = persistence::migrate(&pool)
        .await
        .map_err(|error| Failure::Runtime(format!("migration failed: {error}")))?;
    tracing::info!(applied = ?report.applied, latest = report.latest, "migrations applied");
    let opened = match open_live {
        Some(note) => persistence::recovery::open_live(&pool, &note)
            .await
            .map(Some)
            .map_err(|error| match error {
                persistence::recovery::RecoveryError::Refused(message) => {
                    Failure::Usage(format!("recovery refused: {message}"))
                }
                persistence::recovery::RecoveryError::Store(error) => {
                    Failure::Runtime(format!("recovery failed: {error}"))
                }
            }),
        None => Ok(None),
    };
    pool.close().await;
    match opened? {
        Some(true) => tracing::info!("recovery fence opened with live evidence; audited"),
        Some(false) => tracing::info!("recovery fence already open"),
        None => {}
    }
    Ok(())
}

async fn seed(config: &Config) -> Result<(), Failure> {
    if config.profile != Profile::Local {
        return Err(Failure::Usage(
            "dev-seed writes synthetic data and requires VINK_PROFILE=local".into(),
        ));
    }
    let pool = connect(&config.database_url, "vink-app dev-seed").await?;
    dev_seed::apply(&pool)
        .await
        .map_err(|error| Failure::Runtime(format!("seed failed (run migrate first?): {error}")))?;
    tracing::info!(
        work = %dev_seed::SAMPLE_WORK,
        author = %dev_seed::SAMPLE_AUTHOR,
        "development fixture present"
    );
    Ok(())
}

async fn admin(config: &Config, command: AdminCommand) -> Result<(), Failure> {
    let pool = connect(&config.database_url, "vink-app admin").await?;
    let operator = std::env::var("USER").unwrap_or_else(|_| "operator".to_string());
    let mut conn = pool
        .acquire()
        .await
        .map_err(|e| Failure::Runtime(e.to_string()))?;
    match command {
        AdminCommand::Add(principal, reason) => {
            let client = identity::sign_in_client(config);
            persistence::moderation::grant_admin_seat(
                &mut conn,
                &operator,
                principal,
                reason.as_deref(),
                client
                    .as_ref()
                    .map(|c| c as &dyn persistence::moderation::RecoveryInvalidator),
            )
            .await
            .map_err(|e| match e {
                vink_app::application::ports::StoreError::BotRoleForbidden => {
                    Failure::Usage(format!("{e}; nothing was written"))
                }
                other => Failure::Runtime(format!("admin add failed: {other}")),
            })?;
            println!("added admin seat for {principal}");
        }
        AdminCommand::Remove(principal, reason) => {
            persistence::moderation::remove_admin_seat(
                &mut conn,
                &operator,
                principal,
                reason.as_deref(),
            )
            .await
            .map_err(|e| Failure::Runtime(format!("admin remove failed: {e}")))?;
            println!("removed admin seat for {principal}");
        }
        AdminCommand::List => {
            let seats = persistence::moderation::list_admin_seats(&mut conn)
                .await
                .map_err(|e| Failure::Runtime(format!("admin list failed: {e}")))?;
            for seat in seats {
                println!(
                    "{}\t{}\t{}",
                    seat.principal_id, seat.display_name, seat.created_at
                );
            }
        }
    }
    // Pool::close waits for every checked-out connection. Return this one first, otherwise
    // all three admin commands print success and then wait forever (including verify web).
    drop(conn);
    pool.close().await;
    Ok(())
}

async fn moderator(config: &Config, command: ModeratorCommand) -> Result<(), Failure> {
    let pool = connect(&config.database_url, "vink-app moderator").await?;
    let unavailable = |error: vink_app::application::ports::StoreError| match error {
        vink_app::application::ports::StoreError::UnknownPrincipal => {
            Failure::Usage("the principal has no Vink record".into())
        }
        refused @ vink_app::application::ports::StoreError::BotRoleForbidden => {
            Failure::Usage(format!("{refused}; nothing was written"))
        }
        other => Failure::Runtime(format!("moderator command failed: {other}")),
    };
    match command {
        ModeratorCommand::Appoint(principal, note, expiry) => {
            match persistence::appoint_moderator(&pool, principal, &note, expiry)
                .await
                .map_err(unavailable)?
            {
                persistence::GrantOutcome::Granted(grant) => {
                    println!("granted {grant} to {principal}");
                }
                persistence::GrantOutcome::Existing(grant) => {
                    println!(
                        "{principal} has an existing appointment {grant}; use renew to extend"
                    );
                }
            }
        }
        ModeratorCommand::Renew(principal, note, expiry) => {
            let updated = persistence::renew_moderator(&pool, principal, &note, expiry)
                .await
                .map_err(unavailable)?;
            match updated {
                Some(grant) => println!("renewed {grant} for {principal}"),
                None => {
                    return Err(Failure::Usage(
                        "no renewable appointment or expiry extension".into(),
                    ));
                }
            }
        }
        ModeratorCommand::Revoke(principal) => {
            match persistence::revoke_moderator(&pool, principal)
                .await
                .map_err(unavailable)?
            {
                Some(grant) => println!("revoked {grant} from {principal}"),
                None => println!("{principal} holds no active grant; nothing changed"),
            }
        }
        ModeratorCommand::List => {
            for record in persistence::active_moderators(&pool)
                .await
                .map_err(unavailable)?
            {
                println!(
                    "{}\t{}\t{}\t{}",
                    record.principal, record.display_name, record.granted_at, record.note
                );
            }
        }
    }
    pool.close().await;
    Ok(())
}

async fn principal(config: &Config, command: PrincipalCommand) -> Result<(), Failure> {
    let pool = connect(&config.database_url, "vink-app principal").await?;
    let failed = |error: vink_app::application::ports::StoreError| match error {
        vink_app::application::ports::StoreError::UnknownPrincipal => {
            Failure::Usage("the principal has no Vink record".into())
        }
        other => Failure::Runtime(format!("principal command failed: {other}")),
    };
    match command {
        PrincipalCommand::BackfillHandles => {
            let report = persistence::handle::backfill(&pool).await.map_err(failed)?;
            println!("{report:?}");
        }
        PrincipalCommand::Suspend(principal, reason) => {
            match persistence::suspend_principal(&pool, principal, &reason)
                .await
                .map_err(failed)?
            {
                persistence::SuspensionOutcome::Suspended(id) => {
                    println!("suspended {principal} ({id})");
                }
                persistence::SuspensionOutcome::AlreadySuspended(id) => {
                    println!("{principal} is already suspended ({id}); nothing changed");
                }
            }
        }
        PrincipalCommand::Reinstate(principal) => {
            match persistence::reinstate_principal(&pool, principal)
                .await
                .map_err(failed)?
            {
                Some(id) => println!("lifted suspension {id} of {principal}"),
                None => println!("{principal} is not suspended; nothing changed"),
            }
        }
        PrincipalCommand::List => {
            for record in persistence::active_suspensions(&pool)
                .await
                .map_err(failed)?
            {
                println!(
                    "{}\t{}\t{}\t{}",
                    record.principal, record.display_name, record.suspended_at, record.reason
                );
            }
        }
    }
    pool.close().await;
    Ok(())
}

fn dash(value: Option<impl std::fmt::Display>) -> String {
    value.map_or_else(|| "-".to_string(), |value| value.to_string())
}

/// `vink-app maintenance prune`: deletes sign-in rate-limit windows that ended over a day ago and
/// discussion events whose deliveries all finished over 30 days ago (as `vink-worker` does hourly).
async fn maintenance(config: &Config) -> Result<(), Failure> {
    let pool = connect(&config.database_url, "vink-app maintenance").await?;
    let pruned = Vink::new(PgStore::new(pool.clone()))
        .prune_rate_limits()
        .await
        .map_err(|_| Failure::Runtime("prune failed".into()));
    let events = persistence::outbox::prune(&pool, 30, 1_000)
        .await
        .map_err(|_| Failure::Runtime("outbox prune failed".into()));
    let notices = persistence::notification::prune(
        &pool,
        persistence::notification::REPLAY_HORIZON_DAYS,
        1_000,
    )
    .await
    .map_err(|_| Failure::Runtime("notification prune failed".into()));
    pool.close().await;
    println!("pruned {} expired rate-limit window(s)", pruned?);
    println!("pruned {} finished outbox event(s)", events?);
    println!("pruned {} acknowledged notification event(s)", notices?);
    Ok(())
}

/// `vink-app notifications …` (#346): activation cutover, relay queue health, dead letters,
/// requeue and replay after a receiver restore. Codes, counts and identifiers only.
async fn reputation(config: &Config, command: ReputationCommand) -> Result<(), Failure> {
    use persistence::reputation as outbox;
    use vink_app::domain::reputation::outbox::ActivationChange;
    let pool = connect(&config.database_url, "vink-app reputation").await?;
    let failed = |error: vink_app::application::ports::StoreError| {
        Failure::Runtime(format!("reputation command failed: {error}"))
    };
    let result = match command {
        ReputationCommand::Status => {
            let activation = outbox::activation(&pool).await.map_err(failed)?;
            let backlog = outbox::backlog(&pool).await.map_err(failed)?;
            println!("active\t{}", activation.active());
            println!("epoch\t{}", activation.epoch());
            for (kind, count) in &backlog.per_kind {
                println!("owed_{kind}\t{count}");
            }
            println!(
                "oldest\t{}",
                backlog
                    .oldest_seconds
                    .map_or_else(|| "-".to_string(), |s| format!("{s}s"))
            );
            Ok(())
        }
        ReputationCommand::Coverage => {
            if let Some(report) = persistence::reputation_projection::recovery::coverage(&pool)
                .await
                .map_err(failed)?
            {
                if let Some(at) = report.stopped_since {
                    println!("current incomplete since {at}");
                }
                if let Some((epoch, from, to)) = report.last_checkpoint {
                    println!("checkpoint epoch={epoch} missing_from={from} recovered_at={to}");
                }
                for period in report.periods {
                    let status = if period.covered {
                        "covered"
                    } else {
                        "incomplete"
                    };
                    println!(
                        "{} {} {} {status}",
                        period.calendar.as_str(),
                        period.period.get(),
                        period.starts_at
                    );
                }
            } else {
                println!("projection unavailable");
            }
            Ok(())
        }
        ReputationCommand::Recover(apply) => {
            use persistence::reputation_projection::recovery::{Recovery, recover};
            match recover(&pool, apply).await.map_err(failed)? {
                Recovery::NotReady => Err(Failure::Runtime("initial backfill required".into())),
                Recovery::Inactive => Err(Failure::Runtime(
                    "activate the producer before recovery".into(),
                )),
                Recovery::DrainBeforeStop => Err(Failure::Runtime(
                    "run the worker to drain the stopped epoch and its maturities, then retry"
                        .into(),
                )),
                Recovery::NoGap => {
                    println!("no open coverage gap");
                    Ok(())
                }
                Recovery::Checkpoint {
                    epoch,
                    missing_from,
                    as_of,
                    reflected_events,
                    current_changes,
                    profiles_fixed,
                } => {
                    let mode = if apply {
                        "applied"
                    } else {
                        "dry-run (rolled back)"
                    };
                    println!(
                        "{mode} epoch={epoch} missing_from={missing_from} as_of={as_of} reflected_events={reflected_events} current_changes={current_changes} profiles_fixed={profiles_fixed}"
                    );
                    Ok(())
                }
            }
        }
        ReputationCommand::Backfill(apply) => {
            use persistence::reputation_projection::{BackfillRefusal, backfill};
            match backfill(&pool, apply).await.map_err(failed)? {
                Ok(report) => {
                    println!(
                        "{} ready_at={} week_start={} month_start={} entitlements={} effective={} profiles={} reflected_events={}",
                        if report.applied {
                            "applied"
                        } else {
                            "dry-run (rolled back)"
                        },
                        report.ready_at,
                        report.week_start.get(),
                        report.month_start.get(),
                        report.entitlements,
                        report.effective,
                        report.profiles,
                        report.reflected_events
                    );
                    Ok(())
                }
                Err(BackfillRefusal::NotActive) => Err(Failure::Runtime(
                    "reputation is inactive: activate producers before the backfill".into(),
                )),
                Err(BackfillRefusal::AlreadyReady) => Err(Failure::Runtime(
                    "the projection is already ready; nothing was written".into(),
                )),
            }
        }
        ReputationCommand::Reconcile(fix) => {
            let drift = persistence::reputation_projection::reconcile(&pool, fix)
                .await
                .map_err(failed)?;
            for row in &drift {
                println!(
                    "{}\tstored={:?}\texpected={:?}",
                    row.recipient, row.stored, row.expected
                );
            }
            println!(
                "{} drifted profile(s){}",
                drift.len(),
                if fix { "; rewritten" } else { "" }
            );
            Ok(())
        }
        ReputationCommand::Correct {
            apply,
            key,
            scope,
            note,
        } => {
            use persistence::reputation_projection::{CorrectionOutcome, correct};
            match correct(&pool, &key, scope, &note, apply)
                .await
                .map_err(failed)?
            {
                CorrectionOutcome::RecoveryRequired => Err(Failure::Runtime(
                    "recover the interrupted projection before correcting its entitlements".into(),
                )),
                CorrectionOutcome::NotReady => Err(Failure::Runtime(
                    "the projection is not ready; run the backfill first".into(),
                )),
                CorrectionOutcome::Planned {
                    entitlements,
                    ledger_rows,
                } => {
                    println!(
                        "dry-run: would retire {entitlements} entitlement(s) and restate {ledger_rows} ledger row(s); nothing was written"
                    );
                    Ok(())
                }
                CorrectionOutcome::Applied {
                    entitlements,
                    ledger_rows,
                } => {
                    println!(
                        "applied: retired {entitlements} entitlement(s), restated {ledger_rows} ledger row(s); audited"
                    );
                    Ok(())
                }
                CorrectionOutcome::AlreadyApplied => {
                    println!("already applied under this key; nothing was written");
                    Ok(())
                }
                CorrectionOutcome::KeyReused => Err(Failure::Runtime(
                    "this key was used for another scope; nothing was written".into(),
                )),
            }
        }
        ReputationCommand::Activate(active, note) => {
            match outbox::set_activation(&pool, active, &note)
                .await
                .map_err(failed)?
            {
                ActivationChange::Changed(next) => {
                    println!("active={} epoch={}; audited", next.active(), next.epoch());
                    Ok(())
                }
                ActivationChange::Unchanged(current) => {
                    println!(
                        "unchanged: active={} epoch={}; nothing was written",
                        current.active(),
                        current.epoch()
                    );
                    Ok(())
                }
                ActivationChange::Exhausted => Err(Failure::Runtime(
                    "activation epoch exhausted; nothing was written".into(),
                )),
            }
        }
    };
    pool.close().await;
    result
}

async fn notifications(config: &Config, command: NotificationsCommand) -> Result<(), Failure> {
    use persistence::notification::{self as queue, RequeueOutcome};
    use vink_app::domain::notification::ActivationChange;
    let pool = connect(&config.database_url, "vink-app notifications").await?;
    let failed = |error: vink_app::application::ports::StoreError| {
        Failure::Runtime(format!("notifications command failed: {error}"))
    };
    let result = match command {
        NotificationsCommand::Status => {
            let activation = queue::activation(&pool).await.map_err(failed)?;
            let backlog = queue::backlog(&pool).await.map_err(failed)?;
            println!("active\t{}", activation.active());
            println!("epoch\t{}", activation.epoch());
            println!("eligible\t{}", backlog.eligible);
            println!("scheduled_retry\t{}", backlog.scheduled);
            println!("leased\t{}", backlog.leased);
            println!("dead\t{}", backlog.dead);
            println!(
                "oldest_eligible\t{}",
                backlog
                    .oldest_eligible_seconds
                    .map_or_else(|| "-".to_string(), |s| format!("{s}s"))
            );
            Ok(())
        }
        NotificationsCommand::Activate(active, note) => {
            match queue::set_activation(&pool, active, &note)
                .await
                .map_err(failed)?
            {
                ActivationChange::Changed(next) => {
                    println!("active={} epoch={}; audited", next.active(), next.epoch());
                    Ok(())
                }
                ActivationChange::Unchanged(current) => {
                    println!(
                        "unchanged: active={} epoch={}; nothing was written",
                        current.active(),
                        current.epoch()
                    );
                    Ok(())
                }
                ActivationChange::Exhausted => Err(Failure::Runtime(
                    "activation epoch exhausted; nothing was written".into(),
                )),
            }
        }
        NotificationsCommand::Dead(limit) => {
            for dead in queue::dead_letters(&pool, limit).await.map_err(failed)? {
                println!(
                    "{}\t{}\t{}\tattempts={}\t{}",
                    dead.event_id, dead.event_type, dead.outcome, dead.attempts, dead.finished_at
                );
            }
            Ok(())
        }
        NotificationsCommand::Requeue(event, note) => {
            match queue::requeue(&pool, event, &note).await.map_err(failed)? {
                RequeueOutcome::Requeued { previous_attempts } => {
                    println!("requeued {event} (previous attempts {previous_attempts}); audited");
                    Ok(())
                }
                RequeueOutcome::Refused(state) => Err(Failure::Usage(format!(
                    "refused: the delivery is {}; only a dead letter can be requeued and nothing was written",
                    state.code()
                ))),
                RequeueOutcome::NotFound => Err(Failure::Usage(
                    "no such delivery; nothing was written".into(),
                )),
            }
        }
        NotificationsCommand::Replay(since, note) => {
            let replayed = queue::replay(&pool, since, &note, 10_000)
                .await
                .map_err(failed)?;
            println!("replayed {replayed} acknowledged event(s) created since {since}; audited");
            Ok(())
        }
    };
    pool.close().await;
    result
}

/// `vink-app outbox …`: counts, codes and identifiers only; no comment content is read.
async fn outbox(config: &Config, command: OutboxCommand) -> Result<(), Failure> {
    use persistence::outbox::{self as queue, RequeueOutcome};
    use vink_app::domain::discussion::outbox::Consumer;
    let pool = connect(&config.database_url, "vink-app outbox").await?;
    let failed = |error: vink_app::application::ports::StoreError| {
        Failure::Runtime(format!("outbox command failed: {error}"))
    };
    let result = match command {
        OutboxCommand::Status => {
            let consumers: Vec<&str> = Consumer::ALL.iter().map(|c| c.code()).collect();
            let backlog = queue::backlog(&pool, &consumers).await.map_err(failed)?;
            let age =
                |seconds: Option<i64>| seconds.map_or_else(|| "-".to_string(), |s| format!("{s}s"));
            println!("eligible\t{}", backlog.eligible);
            println!("scheduled_retry\t{}", backlog.scheduled);
            println!("leased\t{}", backlog.leased);
            println!("dead\t{}", backlog.dead);
            println!("unhandled\t{}", backlog.unhandled);
            println!("oldest_eligible\t{}", age(backlog.oldest_eligible_seconds));
            println!("oldest_open\t{}", age(backlog.oldest_open_seconds));
            Ok(())
        }
        OutboxCommand::Dead(limit) => {
            for dead in queue::dead_letters(&pool, limit).await.map_err(failed)? {
                println!(
                    "{}\t{}\t{}\tv{}\t{}\tattempts={}\t{}",
                    dead.event_id,
                    dead.consumer,
                    dead.event_type,
                    dead.schema_version,
                    dead.outcome,
                    dead.attempts,
                    dead.finished_at
                );
            }
            Ok(())
        }
        OutboxCommand::Requeue {
            event,
            consumer,
            note,
        } => match queue::requeue(&pool, event, &consumer, &note)
            .await
            .map_err(failed)?
        {
            RequeueOutcome::Requeued { previous_attempts } => {
                println!(
                    "requeued {event} {consumer} (previous attempts {previous_attempts}); audited"
                );
                Ok(())
            }
            RequeueOutcome::Refused(state) => Err(Failure::Usage(format!(
                "refused: the delivery is {}; only a dead letter can be requeued and nothing was written",
                state.code()
            ))),
            RequeueOutcome::NotFound => Err(Failure::Usage(
                "no such delivery; nothing was written".into(),
            )),
        },
    };
    pool.close().await;
    result
}

async fn post_review(config: &Config, command: PostReviewCommand) -> Result<(), Failure> {
    let enabled = match std::env::var("VINK_POST_REVIEW_REQUESTS").ok().as_deref() {
        None | Some("disabled") => false,
        Some("enabled") => true,
        _ => {
            return Err(Failure::Usage(
                "VINK_POST_REVIEW_REQUESTS: expected enabled|disabled".into(),
            ));
        }
    };
    let pool = connect(&config.database_url, "vink-app post-review").await?;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let failed = |_error| {
        Failure::Runtime("post-review database operation failed; obligation preserved".into())
    };
    let authority = ReviewAuthority::operator();
    let outcome = match command {
        PostReviewCommand::Request(request) => Some(
            vink.request_review(authority, enabled, &request)
                .await
                .map_err(failed)?,
        ),
        PostReviewCommand::Result(result) => Some(
            vink.record_review_result(authority, &result)
                .await
                .map_err(failed)?,
        ),
        PostReviewCommand::Status => {
            for (state, count, age) in persistence::post_review::status(&pool)
                .await
                .map_err(failed)?
            {
                println!("{state}\t{count}\t{}", dash(age));
            }
            None
        }
        PostReviewCommand::Pending => {
            for pending in persistence::post_review::pending(&pool, 100)
                .await
                .map_err(failed)?
            {
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    pending.ticket,
                    pending.comment,
                    pending.version,
                    pending.deadline,
                    pending.overdue
                );
            }
            for (event, reason) in persistence::post_review::quarantines(&pool, 100)
                .await
                .map_err(failed)?
            {
                println!("quarantined\t{event}\t{reason}");
            }
            None
        }
    };
    pool.close().await;
    match outcome {
        Some(ReviewWrite::Accepted(id)) => {
            println!("accepted\t{id}");
            Ok(())
        }
        Some(ReviewWrite::Replayed(id)) => {
            println!("replayed\t{id}");
            Ok(())
        }
        Some(other) => Err(Failure::Usage(format!(
            "post-review refused: {other:?}; nothing written"
        ))),
        None => Ok(()),
    }
}

async fn recovery(config: &Config, command: RecoveryCommand) -> Result<(), Failure> {
    use persistence::recovery::{self as fence, Closed, Fence, RecoveryError};
    let pool = connect(&config.database_url, "vink-app recovery").await?;
    let failed = |error: RecoveryError| match error {
        RecoveryError::Refused(message) => Failure::Usage(format!("recovery refused: {message}")),
        RecoveryError::Store(error) => Failure::Runtime(format!("recovery failed: {error}")),
    };
    let result = match command {
        RecoveryCommand::Status => {
            let state = fence::fence(&pool)
                .await
                .map_err(|error| failed(error.into()))?;
            println!("fence\t{}", state.label());
            match state {
                Fence::Open { evidence } => println!("evidence\t{evidence}"),
                Fence::Closed(Closed::Missing) => {
                    println!(
                        "reason\tno fence row (restored, closed, or populated before the fence)"
                    )
                }
                Fence::Closed(Closed::Unsealed) => {
                    println!("reason\tlogical restore or expired issuance witness")
                }
                Fence::Closed(Closed::Reapplied) => {
                    println!("reason\treceipts reapplied; `recovery open reapplied` is owed")
                }
                Fence::Closed(Closed::Moved { recorded, current }) => println!(
                    "reason\tbound to system {} timeline {}; live is system {} timeline {}",
                    recorded.system_identifier,
                    recorded.timeline_id,
                    current.system_identifier,
                    current.timeline_id
                ),
            }
            Ok(())
        }
        RecoveryCommand::Close(note) => {
            let closed = fence::close(&pool, &note).await.map_err(failed)?;
            println!(
                "{}; audited",
                if closed { "closed" } else { "already closed" }
            );
            Ok(())
        }
        RecoveryCommand::Export(path) => {
            let export = fence::export(&pool).await.map_err(failed)?;
            let bytes = serde_json::to_vec_pretty(&export)
                .map_err(|error| Failure::Runtime(format!("export encoding: {error}")))?;
            write_private(&path, &bytes)?;
            println!(
                "exported {} work and {} account deletions at {}",
                export.work_deletions.len(),
                export.account_deletions.len(),
                export.source_lsn
            );
            Ok(())
        }
        RecoveryCommand::Reapply(path, note) => {
            let bytes = std::fs::read(&path).map_err(|error| {
                Failure::Usage(format!("cannot read {}: {error}", path.display()))
            })?;
            let export: fence::DeletionExport = serde_json::from_slice(&bytes)
                .map_err(|error| Failure::Usage(format!("not a deletion export: {error}")))?;
            let report = fence::reapply(&PgStore::new(pool.clone()), &export, &note)
                .await
                .map_err(failed)?;
            println!(
                "works applied={} present={} absent={}; accounts applied={} present={}; `recovery open reapplied <note>` is next",
                report.works_applied,
                report.works_present,
                report.works_absent,
                report.accounts_applied,
                report.accounts_present
            );
            Ok(())
        }
        RecoveryCommand::Open(evidence, note) => {
            fence::open(&pool, evidence, &note).await.map_err(failed)?;
            println!("open; audited");
            Ok(())
        }
        RecoveryCommand::OpenLive(note) => {
            let opened = fence::open_live(&pool, &note).await.map_err(failed)?;
            println!(
                "{}",
                if opened {
                    "open; audited"
                } else {
                    "already open"
                }
            );
            Ok(())
        }
    };
    pool.close().await;
    result
}

/// The export names every deleted WorkId and account: readable by the operator only.
fn write_private(path: &std::path::Path, bytes: &[u8]) -> Result<(), Failure> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| Failure::Usage(format!("cannot create {}: {error}", path.display())))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| Failure::Runtime(format!("cannot write {}: {error}", path.display())))
}

/// A copy that may predate a committed deletion never serves (#691 AC-06).
async fn require_open_fence(pool: &sqlx::PgPool, process: &str) -> Result<(), Failure> {
    persistence::recovery::require_open(pool, process)
        .await
        .map_err(Failure::Runtime)
}

async fn serve(config: Config, api_only: bool) -> Result<(), Failure> {
    let readiness = lazy_pool(&config.database_url)
        .map_err(|error| Failure::Usage(format!("DATABASE_URL is not usable: {error}")))?;
    require_open_fence(&readiness, "vink-app serve").await?;
    let pool = persistence::recovery::serving_pool(
        &config.database_url,
        config.profile == Profile::Production,
    )
    .map_err(|error| Failure::Usage(format!("DATABASE_URL is not usable: {error}")))?;
    let directory = Arc::new(Vink::new(PgStore::new(pool.clone())));
    let resolver = identity::from_config(&config, directory);
    if config.dev_principal.is_some() {
        tracing::warn!(
            "local identity fixture enabled: loopback requests act as VINK_DEV_PRINCIPAL; this is not authentication"
        );
        if config.identity.is_some() {
            tracing::warn!(
                "the local fixture takes precedence; Identity remains available for readiness and aggregate statistics"
            );
        }
    }
    let probe = config.identity.as_ref().map(|identity| {
        identity::IdentityClient::new(identity.socket.clone(), identity.server_uid)
            .with_codec(identity.codec)
    });
    // #348: the Gateway's inbox socket. Unset leaves inbox routes at `503 dependency_unavailable`.
    let inbox =
        vink_app::notification_inbox::InboxTransport::from_lookup(|key| std::env::var(key).ok())
            .map_err(Failure::Usage)?;
    tracing::info!(
        notification_inbox = if inbox.is_some() {
            "socket"
        } else {
            "no_transport"
        },
        "notification inbox transport"
    );
    // #1035: search samples for Staff analytics, flushed by this process (not the worker).
    let search_settings =
        vink_app::analytics_search::SearchSettings::from_lookup(|key| std::env::var(key).ok())
            .map_err(Failure::Usage)?;
    let search_samples = search_settings.samples();
    let evaluator =
        vink_app::evaluation_settings::EvaluationSettings::from_lookup(config.profile, |key| {
            std::env::var(key).ok()
        })
        .map_err(Failure::Usage)?
        .readiness();
    let media_store = config
        .media_root
        .as_deref()
        .map(|root| vink_app::media::open_store(root, &config.site_root))
        .transpose()
        .map_err(|error| Failure::Runtime(format!("cannot open VINK_MEDIA_ROOT: {error}")))?;
    let media = media_store
        .clone()
        .filter(|_| config.media_uploads)
        .map(|store| {
            vink_app::media::MediaUploads::with_store(
                store,
                vink_app::domain::work_image::UploadLimits::TRIAL,
            )
        })
        .transpose()
        .map_err(|error| Failure::Runtime(format!("cannot start image workers: {error}")))?;
    let state = AppState::new(
        Vink::new(
            PgStore::new(pool.clone())
                .with_evaluator(evaluator)
                .with_image_review(media_store.is_some()),
        ),
        Arc::from(resolver),
        &config.public_origin,
        &config.site_root,
    )
    .with_taxonomy_playground(
        &config,
        std::env::var("VINK_TAXONOMY_PLAYGROUND").ok().as_deref(),
    )
    .with_notification_inbox(inbox.clone().map(|transport| {
        Arc::new(vink_app::notification_inbox::SocketInbox::new(transport))
            as Arc<dyn vink_app::notification_inbox::NotificationInbox>
    }))
    .with_sign_in(identity::sign_in_client(&config))
    .with_sign_in_enabled(config.sign_in_enabled)
    .with_google_enabled(config.auth_google_enabled)
    .with_two_factor_setup(config.auth_two_factor)
    .with_automation_enabled(config.automation_enabled)
    .with_staff(
        config
            .staff
            .as_ref()
            .zip(identity::sign_in_client(&config))
            .map(|(staff, client)| {
                StaffEntrance::new(&staff.origin, client, staff.sign_in_enabled)
            }),
    )
    .with_staff_analytics(vink_app::http::StaffAnalytics::new(
        config.staff_analytics.serving,
        config.staff_analytics.traffic_url.clone(),
    ))
    .with_search_samples(search_samples.clone())
    .with_reputation_reads(config.reputation_reads)
    .with_following_feed_enabled(config.following_feed_enabled)
    .with_legal_draft(config.legal_draft)
    .with_media_uploads(media)
    .with_image_files(media_store.map(vink_app::media::ImageFiles::new))
    .with_trusted_proxies(config.trusted_proxies.clone())
    .with_identity_probe(probe.clone())
    .with_readiness_pool(readiness.clone())
    .with_restricted_role_required(config.profile == Profile::Production)
    .with_work_view_digest_key(config.work_view_digest_key.clone());
    let (state, _push_authority) = if let Ok(environment) =
        std::env::var("VINK_WEB_PUSH_FAKE_ENVIRONMENT")
    {
        if config.profile != Profile::Local
            || !config.bind.ip().is_loopback()
            || !environment.starts_with("local-")
        {
            return Err(Failure::Usage(
                "Web Push fixture requires a loopback Local App and local- environment".into(),
            ));
        }
        let socket = std::env::var_os("VINK_WEB_PUSH_AUTHORITY_SOCKET")
            .ok_or_else(|| Failure::Usage("missing VINK_WEB_PUSH_AUTHORITY_SOCKET".into()))?;
        let uid = std::env::var("VINK_WEB_PUSH_AUTHORITY_CALLER_UID")
            .ok()
            .and_then(|value| value.parse().ok())
            .ok_or_else(|| Failure::Usage("missing Web Push authority caller uid".into()))?;
        let transport = inbox.ok_or_else(|| {
            Failure::Usage("Web Push fixture needs the Notifications inbox socket".into())
        })?;
        let state = state.with_web_push(environment, transport, None);
        let server = vink_app::http::start_push_authority(state.clone(), socket.into(), uid)
            .map_err(|error| {
                Failure::Runtime(format!("cannot start Web Push authority socket: {error}"))
            })?;
        (state, Some(server))
    } else if config.profile == Profile::Production
        && let Some(canary) = std::env::var_os("VINK_WEB_PUSH_CANARY")
    {
        let configured = (|| {
            let canary = canary
                .to_str()?
                .split(',')
                .map(|id| uuid::Uuid::try_parse(id.trim()).map(PrincipalId::from_uuid))
                .collect::<Result<std::collections::HashSet<_>, _>>()
                .ok()?;
            let socket = std::env::var_os("VINK_WEB_PUSH_AUTHORITY_SOCKET")?;
            let uid = std::env::var("VINK_WEB_PUSH_AUTHORITY_CALLER_UID")
                .ok()?
                .parse()
                .ok()?;
            let candidate = state
                .clone()
                .with_web_push("production".into(), inbox?, Some(canary));
            let server =
                vink_app::http::start_push_authority(candidate.clone(), socket.into(), uid).ok()?;
            Some((candidate, Some(server)))
        })();
        configured.unwrap_or_else(|| {
            tracing::warn!("Web Push disabled because canary or authority socket is unavailable");
            (state, None)
        })
    } else {
        (state, None)
    };
    #[cfg(feature = "legacy-ssr")]
    if !api_only && !config.site_root.join("pkg").join("vink.js").exists() {
        tracing::warn!(
            site_root = %config.site_root.display(),
            "browser bundle missing; pages render but will not hydrate (run `cargo xtask build`)"
        );
    }
    let listener = tokio::net::TcpListener::bind(config.bind)
        .await
        .map_err(|error| Failure::Runtime(format!("cannot bind {}: {error}", config.bind)))?;
    if config.identity.is_some() && !config.sign_in_enabled {
        tracing::warn!(
            "sign-in is disabled (VINK_AUTH_SIGN_IN): no new session can start; existing sessions \
             are still verified and can log out"
        );
    }
    tracing::info!(
        bind = %config.bind,
        origin = %config.public_origin,
        profile = ?config.profile,
        sign_in = if config.sign_in_enabled { "enabled" } else { "disabled" },
        google_sign_in = if config.auth_google_enabled { "enabled" } else { "disabled" },
        automation = if config.automation_enabled { "enabled" } else { "disabled" },
        trusted_proxies = !config.trusted_proxies.is_empty(),
        work_views = if config.work_view_digest_key.is_some() { "configured" } else { "unconfigured" },
        "vink-app listening"
    );
    let (stop_sampling, sampling_stopped) = tokio::sync::watch::channel(false);
    let accounts = tokio::spawn(vink_app::analytics_accounts::run(pool.clone(), probe));
    let search_collector = tokio::spawn(
        vink_app::analytics_search::SearchCollector::new(
            pool.clone(),
            search_samples,
            search_settings,
            time::OffsetDateTime::now_utc(),
        )
        .run(sampling_stopped),
    );
    let deletion_reconciler = state.sign_in.clone().map(|client| {
        tokio::spawn(vink_app::account_deletion::reconcile(
            PgStore::new(pool.clone()),
            client,
        ))
    });
    let result = axum::serve(
        listener,
        (if api_only {
            vink_app::http::api_router(state)
        } else {
            router(state)
        })
        .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(runtime::shutdown_signal())
    .await;
    accounts.abort();
    let _ = accounts.await;
    if let Some(reconciler) = deletion_reconciler {
        reconciler.abort();
        let _ = reconciler.await;
    }
    // No request is in flight any more: the final flush closes the search run cleanly.
    let _ = stop_sampling.send(true);
    if tokio::time::timeout(std::time::Duration::from_secs(5), search_collector)
        .await
        .is_err()
    {
        tracing::warn!(
            "search sampling did not finish its final flush; the next start records the gap"
        );
    }
    result.map_err(|error| Failure::Runtime(format!("server error: {error}")))?;
    pool.close().await;
    readiness.close().await;
    tracing::info!("vink-app stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn principal_arguments_are_validated_before_any_configuration() {
        let principal = "22222222-2222-4222-8222-222222222222";
        let id = PrincipalId::parse(principal).unwrap();
        assert_eq!(
            parse_principal(&args(&["suspend", principal, "Spam", "lặp", "lại"])),
            Ok(PrincipalCommand::Suspend(
                id,
                SuspensionReason::parse("Spam lặp lại").unwrap()
            ))
        );
        assert_eq!(
            parse_principal(&args(&["reinstate", principal])),
            Ok(PrincipalCommand::Reinstate(id))
        );
        assert_eq!(
            parse_principal(&args(&["list"])),
            Ok(PrincipalCommand::List)
        );
        for bad in [
            &["suspend", principal][..],
            &["suspend", "not-a-uuid", "lý do"][..],
            &["reinstate"][..],
            &["reinstate", principal, "x"][..],
            &["delete", principal][..],
        ] {
            assert!(parse_principal(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn reputation_arguments_are_validated_before_any_configuration() {
        assert_eq!(
            parse_reputation(&args(&["status"])),
            Ok(ReputationCommand::Status)
        );
        assert_eq!(
            parse_reputation(&args(&["activate", "ops:", "bật", "Điểm", "Vink"])),
            Ok(ReputationCommand::Activate(
                true,
                "ops: bật Điểm Vink".into()
            ))
        );
        assert_eq!(
            parse_reputation(&args(&["deactivate", "ops: tạm dừng"])),
            Ok(ReputationCommand::Activate(false, "ops: tạm dừng".into()))
        );
        assert_eq!(
            parse_reputation(&args(&["backfill", "dry-run"])),
            Ok(ReputationCommand::Backfill(false))
        );
        assert_eq!(
            parse_reputation(&args(&["reconcile", "fix"])),
            Ok(ReputationCommand::Reconcile(true))
        );
        let actor = "22222222-2222-4222-8222-222222222222";
        let work = "33333333-3333-4333-8333-333333333333";
        let correction = parse_reputation(&args(&[
            "correct",
            "apply",
            "case-1",
            &format!("impact:{actor}:{work}"),
            "ops:",
            "bằng",
            "chứng",
        ]))
        .unwrap();
        assert!(matches!(
            correction,
            ReputationCommand::Correct { apply: true, .. }
        ));
        for bad in [
            &["activate"][..],
            &["status", "x"][..],
            &["backfill"][..],
            &["backfill", "now"][..],
            &["reconcile"][..],
            &["correct", "apply", "k", "pair:x:y", "note"][..],
            &["correct", "maybe", "k", "pair:x:y", "note"][..],
            &[][..],
        ] {
            assert!(parse_reputation(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn outbox_arguments_are_validated_before_any_configuration() {
        let event = "0190f0c8-0000-7000-8000-000000000001";
        assert_eq!(parse_outbox(&args(&["status"])), Ok(OutboxCommand::Status));
        assert_eq!(parse_outbox(&args(&["dead"])), Ok(OutboxCommand::Dead(50)));
        assert_eq!(
            parse_outbox(&args(&["dead", "7"])),
            Ok(OutboxCommand::Dead(7))
        );
        assert_eq!(
            parse_outbox(&args(&[
                "requeue",
                event,
                "admission_shadow.v1",
                "Đã",
                "sửa"
            ])),
            Ok(OutboxCommand::Requeue {
                event: uuid::Uuid::parse_str(event).unwrap(),
                consumer: "admission_shadow.v1".into(),
                note: "Đã sửa".into(),
            })
        );
        let long = "x".repeat(501);
        for bad in [
            &["status", "x"][..],
            &["dead", "0"][..],
            &["dead", "1001"][..],
            &["requeue", event, "admission_shadow.v1"][..],
            &["requeue", "not-a-uuid", "admission_shadow.v1", "note"][..],
            &["requeue", event, "admission_shadow.v1", " "][..],
            &["requeue", event, "admission_shadow.v1", &long][..],
            &["purge"][..],
        ] {
            assert!(parse_outbox(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn moderator_arguments_are_validated_before_any_configuration() {
        let principal = "22222222-2222-4222-8222-222222222222";
        let id = PrincipalId::parse(principal).unwrap();
        assert_eq!(
            parse_moderator(&args(&[
                "appoint", principal, "never", "Ban", "biên", "tập"
            ])),
            Ok(ModeratorCommand::Appoint(
                id,
                GrantNote::parse("Ban biên tập").unwrap(),
                None
            ))
        );
        assert_eq!(
            parse_moderator(&args(&["revoke", principal])),
            Ok(ModeratorCommand::Revoke(id))
        );
        assert_eq!(
            parse_moderator(&args(&["list"])),
            Ok(ModeratorCommand::List)
        );
        assert!(
            matches!(parse_moderator(&args(&["renew", principal, "2099-12-01T00:00:00Z", "Gia hạn"])),
            Ok(ModeratorCommand::Renew(principal_id,_,Some(_))) if principal_id == id)
        );
        for bad in [
            &["grant", principal][..],
            &["grant", principal, "old comment-only grant"],
            &["appoint", principal, "2000-01-01T00:00:00Z", "past"],
            &["renew", principal, "tomorrow", "invalid"],
            &["grant", "not-a-uuid", "note"],
            &["revoke"],
            &["revoke", principal, "extra"],
            &["list", "extra"],
            &["promote", principal],
            &[],
        ] {
            assert!(parse_moderator(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
