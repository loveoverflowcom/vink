//! Operator-only entrypoint. A role UUID identifies the person on whose
//! instructions the operator acts. Approval evidence stays outside the App.
//! Never echo submitted text, a withdrawal reason or a JSON parser error.
use std::io::Read;
use uuid::Uuid;
use vink_app::application::{
    Vink,
    sketches::{Change, Editor, Error},
};
use vink_app::config::Config;
use vink_app::domain::{
    ids::PrincipalId,
    sketches::{Approval, MAX_BYTES, Pointer, Revision},
    taxonomy::TagLabel,
};
use vink_app::persistence::PgStore;

use super::{Failure, connect};

pub(super) enum Command {
    List,
    Tags,
    Edit(Editor, Box<Change>),
}

fn id(raw: &str) -> Result<Uuid, &'static str> {
    Uuid::parse_str(raw).map_err(|_| "expected UUID")
}

fn number(raw: &str) -> Result<i32, &'static str> {
    raw.parse::<i32>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or("expected positive revision")
}

fn actor(role: &str, raw: &str) -> Result<Editor, &'static str> {
    let principal = PrincipalId::from_uuid(id(raw)?);
    match role {
        "--admin" => Ok(Editor::Admin(principal)),
        "--moderator" => Ok(Editor::Moderator(principal)),
        _ => Err("expected --admin or --moderator"),
    }
}

fn read(path: &str) -> Result<Revision, &'static str> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "cannot read input")?;
    Revision::parse(&bytes)
}

pub(super) fn parse(command: &str, args: &[String]) -> Result<Command, &'static str> {
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let label = |s: &str| TagLabel::parse(s).map_err(|_| "invalid tag label");
    let admin = |raw: &str| actor("--admin", raw);
    let (editor, change) = match (command, args.as_slice()) {
        ("sketch", ["list"]) => return Ok(Command::List),
        ("sketch-tag", ["list"]) => return Ok(Command::Tags),
        ("sketch-tag", ["create", name, "--admin", who]) => {
            (admin(who)?, Change::CreateTag(label(name)?))
        }
        ("sketch-tag", ["rename", tag, name, "--admin", who]) => {
            (admin(who)?, Change::RenameTag(id(tag)?, label(name)?))
        }
        ("sketch-tag", ["retire", tag, "--admin", who]) => {
            (admin(who)?, Change::RetireTag(id(tag)?))
        }
        ("sketch", ["import", file, role, who]) => (actor(role, who)?, Change::Import(read(file)?)),
        (
            "sketch",
            [
                "publish",
                sketch,
                revision,
                digest,
                "--admin",
                who,
                "--replaces",
                old,
            ],
        ) => {
            let replaces = match *old {
                "none" => Pointer::Never,
                s if s.starts_with("withdrawn:") => Pointer::Withdrawn(number(&s[10..])?),
                s => Pointer::Public(number(s)?),
            };
            (
                admin(who)?,
                Change::Publish(Approval {
                    id: id(sketch)?,
                    revision: number(revision)?,
                    digest: (*digest).to_owned(),
                    replaces,
                }),
            )
        }
        (
            "sketch",
            [
                "withdraw",
                sketch,
                "--current",
                revision,
                role,
                who,
                "--reason",
                reason,
            ],
        ) => (
            actor(role, who)?,
            Change::Withdraw {
                id: id(sketch)?,
                current: number(revision)?,
                reason: (*reason).into(),
            },
        ),
        _ => return Err("invalid sketch arguments"),
    };
    Ok(Command::Edit(editor, Box::new(change)))
}

pub(super) async fn run(config: &Config, command: Command) -> Result<(), Failure> {
    let pool = connect(&config.database_url, "vink-app sketch").await?;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let result = execute(&vink, command).await;
    pool.close().await;
    result.map_err(|e| match e {
        Error::Refused(reason) => Failure::Usage(reason.into()),
        Error::Storage(
            vink_app::application::ports::StoreError::PrincipalSuspended
            | vink_app::application::ports::StoreError::UnknownPrincipal,
        ) => Failure::Usage("editor unavailable".into()),
        Error::Storage(_) => {
            Failure::Runtime("storage failure, check status before retrying".into())
        }
    })
}

async fn execute(vink: &Vink<PgStore>, command: Command) -> Result<(), Error> {
    match command {
        Command::List => {
            for s in vink.sketch_status().await? {
                let current = match s.published {
                    None => "none".to_string(),
                    Some(n) if s.withdrawn => format!("withdrawn:{n}"),
                    Some(n) => n.to_string(),
                };
                println!("{}\t{}\t{}\t{current}", s.id, s.revision, s.digest);
            }
        }
        Command::Tags => {
            for (tag, retired) in vink.sketch_tags().await? {
                let state = if retired { "retired" } else { "active" };
                println!("{}\t{state}\t{}\t{}", tag.id, tag.slug, tag.label);
            }
        }
        Command::Edit(actor, change) => {
            let r = vink.edit_sketch(actor, *change).await?;
            if r.similar_label {
                eprintln!("a similar tag exists after accent folding");
            }
            let outcome = if r.unchanged {
                "unchanged"
            } else {
                "committed"
            };
            println!(
                "{outcome}\t{}\t{}\t{}",
                r.id,
                super::dash(r.revision),
                super::dash(r.digest)
            );
        }
    }
    Ok(())
}
