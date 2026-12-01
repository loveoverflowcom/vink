//! `vink-app tag …`: the operator's only entrypoint to the curated catalog (TAG-PR-03 #97
//! CHOICE-02 A) and to Admin overrides of one public revision (Taxonomy V2 #736). Part of the
//! `vink-app` binary, not the library.
//!
//! Every input is validated by the application before any configuration is read or any
//! connection is made. A change names the version the operator last read (`tag list`, `tag
//! overrides`) and is audited in its own transaction as the database credential that ran it.
//! Output prints identities, slugs and labels only: never manuscript text or a private draft.
//! Exit codes: 0 committed; 2 invalid input, refused or conflicted (nothing written: read again
//! and decide again); 1 runtime failure (unknown whether it committed: read again to reconcile;
//! a retry with the same version is a conflict, never a second write).

use vink_app::application::Vink;
use vink_app::application::catalog::{
    CatalogError, CatalogRejection, CatalogRequest, ChangeCatalog, CuratorAuthority, facet_code,
};
use vink_app::application::classification::{
    ClassificationAuthority, OverrideError, OverrideRejection, OverrideTag, WorkOverride,
};
use vink_app::config::Config;
use vink_app::domain::taxonomy::{
    CatalogCommand, CatalogTag, OverrideAction, OverrideKind, SlugKind, TagDescription, TagLabel,
    TagSlug, TagStatus, TreeRefusal,
};
use vink_app::persistence::PgStore;

use super::{DEFAULT_HISTORY, Failure, connect, dash};

/// Operator command on the curated tag catalog or on a revision's overrides.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TagCommand {
    List,
    History(i64),
    Change(CatalogCommand),
    Overrides { work: String, revision: String },
    Override(WorkOverride),
}

pub(super) fn parse(args: &[String]) -> Result<TagCommand, String> {
    let rest = |from: usize| args.get(from..).unwrap_or_default().join(" ");
    let version = || -> Result<i64, String> {
        args.get(1)
            .and_then(|raw| raw.parse().ok())
            .ok_or_else(|| "expected the catalog version from `vink-app tag list`".to_string())
    };
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    let request = match args.first().map(String::as_str) {
        Some("list") if args.len() == 1 => return Ok(TagCommand::List),
        Some("history") if args.len() <= 2 => {
            let limit = match args.get(1) {
                None => DEFAULT_HISTORY,
                Some(raw) => raw.parse().map_err(|_| "expected a history limit")?,
            };
            return Ok(TagCommand::History(limit));
        }
        Some("overrides") if args.len() == 3 => {
            return Ok(TagCommand::Overrides {
                work: arg(1),
                revision: arg(2),
            });
        }
        Some("override") => return parse_override(args),
        Some("create") if args.len() >= 4 => CatalogRequest::Create {
            facet: arg(2),
            label: rest(3),
        },
        Some("create-child") if args.len() >= 4 => CatalogRequest::CreateChild {
            parent: arg(2),
            label: rest(3),
        },
        Some("rename") if args.len() >= 4 => CatalogRequest::Rename {
            tag: arg(2),
            label: rest(3),
        },
        Some("describe") if args.len() >= 3 => CatalogRequest::Describe {
            tag: arg(2),
            description: (args.len() > 3).then(|| rest(3)),
        },
        Some("alias") if args.len() >= 4 => CatalogRequest::AddAlias {
            tag: arg(2),
            label: rest(3),
        },
        Some("retire") if (3..=4).contains(&args.len()) => CatalogRequest::Retire {
            tag: arg(2),
            successor: args.get(3).cloned(),
        },
        Some("merge") if args.len() == 4 => CatalogRequest::Merge {
            source: arg(2),
            target: arg(3),
        },
        _ => {
            return Err("expected `list`, `history [<limit>]`, `overrides <work> <revision>`, `override add|exclude|clear …` or `create|create-child|rename|describe|alias|retire|merge <catalog-version> …`".into());
        }
    };
    let change = ChangeCatalog {
        expected_version: version()?,
        request,
    };
    change
        .validate()
        .map(TagCommand::Change)
        .map_err(|error| format!("{}: {error}", error.field()))
}

fn parse_override(args: &[String]) -> Result<TagCommand, String> {
    let kind = match args.get(1).map(String::as_str) {
        Some("add") => OverrideKind::Add,
        Some("exclude") => OverrideKind::Exclude,
        Some("clear") => OverrideKind::Clear,
        _ => return Err("expected `override add|exclude|clear <override-version> <work> <revision> <tag> <reason>`".into()),
    };
    if args.len() < 7 {
        return Err("expected `override add|exclude|clear <override-version> <work> <revision> <tag> <reason>` (the reason is required)".into());
    }
    let expected_version = args[2]
        .parse()
        .map_err(|_| "expected the override version from `vink-app tag overrides`")?;
    OverrideTag {
        expected_version,
        work: args[3].clone(),
        revision: args[4].clone(),
        tag: args[5].clone(),
        kind,
        reason: args[6..].join(" "),
    }
    .validate()
    .map(TagCommand::Override)
    .map_err(|error| format!("{}: {error}", error.field()))
}

fn tag_line(tag: &CatalogTag) -> String {
    let (status, successor, merged_into) = match tag.status() {
        TagStatus::Active => ("active", None, None),
        TagStatus::Retired { successor } => ("retired", successor, None),
        TagStatus::Merged { into } => ("merged", None, Some(into)),
    };
    format!(
        "tag\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        tag.id(),
        facet_code(tag.facet()),
        status,
        tag.slug().as_str(),
        tag.label().as_str(),
        dash(successor),
        dash(tag.description().map(TagDescription::as_str)),
        dash(tag.parent()),
        dash(merged_into),
    )
}

const fn kind_name(kind: SlugKind) -> &'static str {
    match kind {
        SlugKind::Canonical => "canonical",
        SlugKind::Alias => "alias",
        SlugKind::Former => "former",
    }
}

const fn override_kind(kind: OverrideKind) -> &'static str {
    match kind {
        OverrideKind::Add => "add",
        OverrideKind::Exclude => "exclude",
        OverrideKind::Clear => "clear",
    }
}

const fn override_action(action: OverrideAction) -> &'static str {
    match action {
        OverrideAction::Add => "add",
        OverrideAction::Exclude => "exclude",
    }
}

fn tree_refusal(refusal: TreeRefusal) -> String {
    use vink_app::domain::taxonomy::MergeRefusal as M;
    match refusal {
        TreeRefusal::UnknownTag(id) => format!("no tag has id {id}"),
        TreeRefusal::TagIdTaken => "the generated tag id is taken; run it again".into(),
        TreeRefusal::FormUnderParent => "a form has no parent".into(),
        TreeRefusal::ParentIsForm => "the parent is a form; children sit under root themes".into(),
        TreeRefusal::ParentIsChild => {
            "the parent is a child theme; a theme tree has two levels".into()
        }
        TreeRefusal::ParentNotActive => "the parent is not active".into(),
        TreeRefusal::NotActive => "the tag is not active".into(),
        TreeRefusal::HasActiveChildren => {
            "the root still has active children; retire or merge them first".into()
        }
        TreeRefusal::InvalidSuccessor(error) => format!("invalid successor: {error:?}"),
        TreeRefusal::Integrity(error) => format!("catalog integrity: {error}"),
        TreeRefusal::Merge(refusal) => match refusal {
            M::SameTag => "a tag cannot merge into itself".into(),
            M::SourceNotActive => "the merge source is not active".into(),
            M::TargetNotActive => "the merge target is not active".into(),
            M::OtherFacet => "a merge never crosses facets".into(),
            M::OtherLevel => "a root and a child never merge".into(),
            M::OtherParent => "two children merge only under the same parent".into(),
            M::SourceHasChildren => {
                "the merge source has (or had) children; a root with children is never merged"
                    .into()
            }
        },
    }
}

fn refusal(rejection: CatalogRejection) -> String {
    match rejection {
        CatalogRejection::NotCurator => "no curator authority".into(),
        CatalogRejection::UnknownTag => "no tag has this id".into(),
        CatalogRejection::TagIdTaken => "the generated tag id is taken; run it again".into(),
        CatalogRejection::SlugTaken { holder } => {
            format!("the label's slug already names tag {holder} (its name, alias or former name)")
        }
        CatalogRejection::Retired => "the tag is retired; retirement is terminal".into(),
        CatalogRejection::Merged { into } => {
            format!("the tag is merged into {into}; a merge is terminal")
        }
        CatalogRejection::AliasIsCanonicalName => "the alias spells the tag's own name".into(),
        CatalogRejection::InvalidSuccessor(error) => format!("invalid successor: {error:?}"),
        CatalogRejection::Tree(refusal) => tree_refusal(refusal),
    }
}

fn override_refusal(rejection: OverrideRejection) -> String {
    match rejection {
        OverrideRejection::NotAuthorized => "no classification authority".into(),
        OverrideRejection::NotReadable => {
            "the revision is not the work's readable publication now (never public, replaced, private, withdrawn or deleted)".into()
        }
        OverrideRejection::UnknownTag(id) => format!("no tag has id {id}"),
        OverrideRejection::NotChild(id) => {
            format!("{id} is a form or a root theme; overrides attach child themes only")
        }
        OverrideRejection::Retired(id) => {
            format!("{id} is retired; it can be excluded or cleared, never added")
        }
    }
}

pub(super) async fn run(config: &Config, command: TagCommand) -> Result<(), Failure> {
    let pool = connect(&config.database_url, "vink-app tag").await?;
    let vink = Vink::new(PgStore::new(pool.clone()));
    let failed = |error: CatalogError| match error {
        CatalogError::Invalid(input) => Failure::Usage(format!("{}: {input}", input.field())),
        CatalogError::Conflict { current } => Failure::Usage(format!(
            "the catalog changed: it is at version {}; nothing was written. Read it again with `vink-app tag list` and decide again",
            current.get()
        )),
        CatalogError::Rejected(rejection) => Failure::Usage(format!(
            "refused: {}; nothing was written",
            refusal(rejection)
        )),
        other => Failure::Runtime(format!("tag command failed: {other}")),
    };
    let override_failed = |error: OverrideError| match error {
        OverrideError::Invalid(input) => Failure::Usage(format!("{}: {input}", input.field())),
        OverrideError::Conflict { current } => Failure::Usage(format!(
            "the revision's overrides changed: they are at version {}; nothing was written. Read them again with `vink-app tag overrides` and decide again",
            current.get()
        )),
        OverrideError::Rejected(rejection) => Failure::Usage(format!(
            "refused: {}; nothing was written",
            override_refusal(rejection)
        )),
        OverrideError::NotFound => {
            Failure::Usage("no revision with this id belongs to this work".into())
        }
        other => Failure::Runtime(format!("tag override failed: {other}")),
    };
    match command {
        TagCommand::List => {
            let listing = vink.catalog_listing().await.map_err(failed)?;
            println!("catalog version\t{}", listing.version.get());
            for entry in &listing.entries {
                println!("{}", tag_line(&entry.tag));
                for name in &entry.names {
                    println!(
                        "name\t{}\t{}\t{}\t{}",
                        entry.tag.id(),
                        kind_name(name.kind),
                        name.slug.as_str(),
                        dash(name.alias_label.as_ref().map(TagLabel::as_str)),
                    );
                }
            }
        }
        TagCommand::History(limit) => {
            for record in vink.catalog_history(limit).await.map_err(failed)? {
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    record.version.get(),
                    record.recorded_at,
                    record.operation.name(),
                    record.tag,
                    dash(record.slug.as_ref().map(TagSlug::as_str)),
                    dash(record.successor),
                    if record.changed {
                        "changed"
                    } else {
                        "unchanged"
                    },
                    record.authority,
                    record.database_role,
                    dash(record.parent),
                    dash(record.target),
                );
            }
        }
        TagCommand::Change(command) => {
            let changed = vink
                .change_catalog(CuratorAuthority::operator(), command)
                .await
                .map_err(failed)?;
            let write = &changed.write;
            println!(
                "catalog version {}: {} {}{}",
                write.version().get(),
                changed.operation.name(),
                changed.subject,
                if write.changed() {
                    ""
                } else {
                    " (same state; nothing else changed)"
                }
            );
            if let Some(tag) = write.tag() {
                println!("{}", tag_line(tag));
            }
            for slug in write.slugs() {
                println!(
                    "name\t{}\t{}\t{}",
                    slug.tag,
                    kind_name(slug.kind.slug_kind()),
                    slug.slug.as_str()
                );
            }
        }
        TagCommand::Overrides { work, revision } => {
            let state = vink
                .revision_overrides(&work, &revision)
                .await
                .map_err(override_failed)?;
            println!(
                "revision\t{work}\t{revision}\t{}",
                if state.readable {
                    "readable"
                } else {
                    "not-readable"
                }
            );
            println!("override version\t{}", state.version.get());
            for found in &state.overrides {
                println!(
                    "override\t{}\t{}\t{}\t{}",
                    found.tag,
                    override_action(found.action),
                    found.version.get(),
                    dash(found.group),
                );
            }
            for record in &state.history {
                println!(
                    "change\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    record.version.get(),
                    record.recorded_at,
                    override_kind(record.kind),
                    record.tag,
                    record.group,
                    if record.changed {
                        "changed"
                    } else {
                        "unchanged"
                    },
                    record.authority,
                    record.database_role,
                    dash(record.reason.as_deref()),
                );
            }
        }
        TagCommand::Override(request) => {
            let (work, command) = (request.work, request.command);
            let write = vink
                .override_revision_tag(ClassificationAuthority::operator(), request)
                .await
                .map_err(override_failed)?;
            println!(
                "override version {}: {} {} (group {}) on {work}/{}{}",
                write.version().get(),
                override_kind(command.kind),
                command.tag,
                write.group(),
                command.revision,
                if write.changed() {
                    ""
                } else {
                    " (same state; nothing else changed)"
                }
            );
            for found in write.overrides() {
                println!("override\t{}\t{}", found.tag, override_action(found.action));
            }
        }
    }
    pool.close().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn tag_changes_are_validated_by_the_application_before_any_configuration() {
        use vink_app::domain::taxonomy::{CatalogChange, TagFacet};
        let tag = "a0000000-0000-4000-8000-000000000011";
        let other = "a0000000-0000-4000-8000-000000000012";
        let Ok(TagCommand::Change(created)) =
            parse(&args(&["create", "3", "theme", "  Ký", "ức "]))
        else {
            panic!("create must parse");
        };
        assert_eq!(created.expected.get(), 3);
        let CatalogChange::Create {
            facet,
            label,
            parent: None,
            ..
        } = &created.change
        else {
            panic!("{created:?}");
        };
        assert_eq!((*facet, label.as_str()), (TagFacet::Theme, "Ký ức"));
        let Ok(TagCommand::Change(child)) = parse(&args(&["create-child", "4", tag, "Tình", "mẹ"]))
        else {
            panic!("create-child must parse");
        };
        assert!(matches!(
            child.change,
            CatalogChange::Create { facet: TagFacet::Theme, parent: Some(p), .. } if p.to_string() == tag
        ));
        let Ok(TagCommand::Change(described)) = parse(&args(&["describe", "4", tag])) else {
            panic!("describe without text clears");
        };
        assert!(matches!(
            described.change,
            CatalogChange::Describe {
                description: None,
                ..
            }
        ));
        assert!(matches!(
            parse(&args(&["retire", "4", tag, tag])),
            Ok(TagCommand::Change(_))
        ));
        assert!(matches!(
            parse(&args(&["merge", "4", tag, other])),
            Ok(TagCommand::Change(CatalogCommand {
                change: CatalogChange::Merge { .. },
                ..
            }))
        ));
        assert_eq!(parse(&args(&["list"])), Ok(TagCommand::List));
        assert_eq!(
            parse(&args(&["history"])),
            Ok(TagCommand::History(DEFAULT_HISTORY))
        );
        assert_eq!(parse(&args(&["history", "5"])), Ok(TagCommand::History(5)));
        for (bad, needle) in [
            (&["create", "x", "theme", "Ký ức"][..], "catalog version"),
            (&["create", "0", "theme", "Ký ức"][..], "catalog_version"),
            (&["create", "1", "genre", "Ký ức"][..], "facet"),
            (&["create", "1", "theme", "海"][..], "label"),
            (&["create-child", "1", "x", "Tình mẹ"][..], "parent"),
            (&["rename", "1", "not-a-tag", "Ký ức"][..], "tag"),
            (&["alias", "1", tag, "   "][..], "label"),
            (&["retire", "1", tag, "x"][..], "successor"),
            (&["retire", "1", tag, tag, "x"][..], "expected"),
            (&["create", "1", "theme"][..], "expected"),
            (&["merge", "1", tag][..], "expected"),
            (&["merge", "1", tag, "x"][..], "target"),
            (&["delete", tag][..], "expected"),
            (&["list", "x"][..], "expected"),
            (&["history", "x"][..], "history limit"),
        ] {
            let error = parse(&args(bad)).expect_err("must be refused");
            assert!(error.contains(needle), "{bad:?}: {error}");
        }
    }

    #[test]
    fn override_commands_need_ids_a_version_and_a_reason_before_any_configuration() {
        let work = "b0000000-0000-4000-8000-000000000001";
        let revision = "c0000000-0000-4000-8000-000000000001";
        let tag = "a0000000-0000-4000-8000-000000000021";
        let Ok(TagCommand::Override(parsed)) = parse(&args(&[
            "override", "exclude", "3", work, revision, tag, "nhãn", "sai", "chủ", "đề",
        ])) else {
            panic!("override must parse");
        };
        assert_eq!(parsed.command.kind, OverrideKind::Exclude);
        assert_eq!(parsed.command.expected.get(), 3);
        assert_eq!(parsed.reason.as_str(), "nhãn sai chủ đề");
        assert_eq!(
            parse(&args(&["overrides", work, revision])),
            Ok(TagCommand::Overrides {
                work: work.into(),
                revision: revision.into()
            })
        );
        let long = "x".repeat(201);
        for (bad, needle) in [
            (
                &["override", "pin", "1", work, revision, tag, "r"][..],
                "add|exclude|clear",
            ),
            (
                &["override", "add", "1", work, revision, tag][..],
                "reason is required",
            ),
            (
                &["override", "add", "x", work, revision, tag, "r"][..],
                "override version",
            ),
            (
                &["override", "add", "0", work, revision, tag, "r"][..],
                "override_version",
            ),
            (
                &["override", "add", "1", "x", revision, tag, "r"][..],
                "work",
            ),
            (
                &["override", "add", "1", work, "x", tag, "r"][..],
                "revision",
            ),
            (
                &["override", "add", "1", work, revision, "x", "r"][..],
                "tag",
            ),
            (
                &["override", "add", "1", work, revision, tag, long.as_str()][..],
                "reason",
            ),
            (&["overrides", work][..], "expected"),
        ] {
            let error = parse(&args(bad)).expect_err("must be refused");
            assert!(error.contains(needle), "{bad:?}: {error}");
        }
    }
}
