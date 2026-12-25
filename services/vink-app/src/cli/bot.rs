//! `vink-app bot …`: the only way to create a bot account or edit its profile (#1278). Part of the
//! `vink-app` binary, not the library.
//!
//! Suspending and reinstating a bot is `vink-app principal suspend|reinstate`, as for a member.
//! Exit codes: 0 done; 2 invalid input or refused (nothing written); 1 runtime failure.

use uuid::Uuid;

use vink_app::application::ports::StoreError;
use vink_app::application::profile::ProfileError;
use vink_app::config::Config;
use vink_app::domain::ids::PrincipalId;
use vink_app::domain::principal::{PenName, Standing};
use vink_app::persistence::PgStore;
use vink_app::persistence::bot::{self, BotEdit, BotError};

use super::{Failure, connect, dash};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum BotCommand {
    Create(Uuid, PenName),
    Edit(PrincipalId, BotEdit),
    List,
}

pub(super) fn parse(args: &[String]) -> Result<BotCommand, String> {
    let rest = || args.get(2..).unwrap_or_default().join(" ");
    let bot = || {
        args.get(1)
            .and_then(|raw| PrincipalId::parse(raw))
            .ok_or_else(|| "expected the principal UUID from `vink-app bot list`".to_string())
    };
    match args.first().map(String::as_str) {
        Some("list") if args.len() == 1 => Ok(BotCommand::List),
        Some("create") if args.len() >= 3 => {
            let subject = Uuid::parse_str(&args[1])
                .ok()
                .filter(|subject| !subject.is_nil())
                .ok_or("expected the automation subject UUID issued by Identity")?;
            let pen_name = PenName::parse(&rest())
                .ok_or("expected a one-line pen name of 1 to 80 characters")?;
            Ok(BotCommand::Create(subject, pen_name))
        }
        Some("rename") if args.len() >= 3 => {
            Ok(BotCommand::Edit(bot()?, BotEdit::PenName(rest())))
        }
        Some("bio") if args.len() >= 2 => Ok(BotCommand::Edit(
            bot()?,
            BotEdit::Bio(Some(rest()).filter(|bio| !bio.trim().is_empty())),
        )),
        Some("avatar") if args.len() == 3 => Ok(BotCommand::Edit(
            bot()?,
            BotEdit::Avatar((args[2] != "none").then(|| args[2].clone())),
        )),
        _ => Err("expected `create <subject-uuid> <pen-name>`, `rename <principal-uuid> <pen-name>`, `bio <principal-uuid> [<bio>]`, `avatar <principal-uuid> <avatar-id|none>` or `list`".into()),
    }
}

pub(super) async fn run(config: &Config, command: BotCommand) -> Result<(), Failure> {
    let pool = connect(&config.database_url, "vink-app bot").await?;
    let store = PgStore::new(pool.clone());
    match command {
        BotCommand::Create(subject, pen_name) => {
            let bot = bot::create(&store, subject, &pen_name)
                .await
                .map_err(stored)?;
            let principal = bot.bound.principal;
            if bot.created {
                println!("created bot {principal} for subject {subject}");
            } else {
                println!("subject {subject} already has bot {principal}; nothing changed");
            }
        }
        BotCommand::Edit(principal, edit) => {
            let profile = bot::edit(&store, principal, edit).await.map_err(refused)?;
            println!(
                "saved bot {principal}\t{}\t@{}\tversion {}",
                profile.pen_name, profile.handle, profile.profile_version
            );
        }
        BotCommand::List => {
            for bot in bot::list(&pool).await.map_err(stored)? {
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}",
                    bot.principal,
                    bot.subject,
                    bot.display_name,
                    dash(bot.handle),
                    dash(bot.avatar_id),
                    match bot.standing {
                        Standing::Active => "active",
                        Standing::Suspended => "suspended",
                    }
                );
            }
        }
    }
    pool.close().await;
    Ok(())
}

fn stored(error: StoreError) -> Failure {
    match error {
        StoreError::UnknownPrincipal => Failure::Usage("the principal has no Vink record".into()),
        StoreError::PrincipalSuspended => {
            Failure::Usage("the bot is suspended; reinstate it before editing its profile".into())
        }
        other => Failure::Runtime(format!("bot command failed: {other}")),
    }
}

fn refused(error: BotError) -> Failure {
    match error {
        BotError::NotBot => {
            Failure::Usage("the principal is a member, not a bot; nothing was written".into())
        }
        BotError::Profile(ProfileError::Store(error)) => stored(error),
        BotError::Profile(ProfileError::Invalid(field)) => {
            Failure::Usage(format!("invalid {field}; nothing was written"))
        }
        BotError::Profile(ProfileError::Stale(version)) => Failure::Usage(format!(
            "the profile changed to version {version} meanwhile; nothing was written, run it again"
        )),
        BotError::Profile(other) => Failure::Runtime(format!("bot command failed: {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn bot_arguments_are_validated_before_any_configuration() {
        let raw = "22222222-2222-4222-8222-222222222222";
        let id = PrincipalId::parse(raw).unwrap();
        let edit = |edit| Ok(BotCommand::Edit(id, edit));
        assert_eq!(
            parse(&args(&["create", raw, "Bút", "Đỏ"])),
            Ok(BotCommand::Create(
                Uuid::parse_str(raw).unwrap(),
                PenName::parse("Bút Đỏ").unwrap()
            ))
        );
        assert_eq!(
            parse(&args(&["rename", raw, "Bút", "Xanh"])),
            edit(BotEdit::PenName("Bút Xanh".into()))
        );
        assert_eq!(
            parse(&args(&["bio", raw, "Tổng hợp", "tin sách"])),
            edit(BotEdit::Bio(Some("Tổng hợp tin sách".into())))
        );
        assert_eq!(parse(&args(&["bio", raw])), edit(BotEdit::Bio(None)));
        assert_eq!(
            parse(&args(&["avatar", raw, "robot-but-do"])),
            edit(BotEdit::Avatar(Some("robot-but-do".into())))
        );
        assert_eq!(
            parse(&args(&["avatar", raw, "none"])),
            edit(BotEdit::Avatar(None))
        );
        assert_eq!(parse(&args(&["list"])), Ok(BotCommand::List));
        for bad in [
            &["create", raw][..],
            &["create", raw, "  "][..],
            &["create", "not-a-uuid", "Bút Đỏ"][..],
            &["create", "00000000-0000-0000-0000-000000000000", "Bút Đỏ"][..],
            &["rename", raw][..],
            &["avatar", raw][..],
            &["avatar", raw, "a", "b"][..],
            &["list", "x"][..],
            &["delete", raw][..],
            &[][..],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
