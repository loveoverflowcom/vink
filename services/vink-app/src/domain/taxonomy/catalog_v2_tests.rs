//! Taxonomy V2 catalog decisions as the PostgreSQL adapter runs them (#736): `decide_catalog_change`
//! on the rows a transaction locked (subject, parent, target, successor, child rows) applies the
//! same tree rules as `decide_tree_change`; public tags show a merged identity as its chain end;
//! catalog lists continue by a cursor bound to their scope. Expected values are written by hand
//! from Q03, Q16, Q20–Q22 and the #736 rules, never computed by the code under test.
use uuid::Uuid;

use super::*;
use crate::domain::ids::{PrincipalId, TagId};
use crate::domain::principal::Standing;

fn id(n: u128) -> TagId {
    TagId::from_uuid(Uuid::from_u128(n))
}

fn tag(n: u128, facet: TagFacet, label: &str, status: TagStatus) -> CatalogTag {
    let label = TagLabel::parse(label).unwrap();
    CatalogTag::restore(id(n), facet, label.clone(), label.slug(), None, status).unwrap()
}

fn theme(n: u128, label: &str) -> CatalogTag {
    tag(n, TagFacet::Theme, label, TagStatus::Active)
}

const THO: u128 = 1;
const KY_UC: u128 = 10;
const GIA_DINH: u128 = 20;
const TINH_ME: u128 = 21;
const TINH_CHA: u128 = 22;
const NEW: u128 = 99;

fn facts(subject: Option<CatalogTag>) -> CatalogFacts {
    CatalogFacts {
        can_curate: true,
        version: CatalogVersion::FIRST,
        subject,
        slug_holder: None,
        successor: None,
        parent: None,
        target: None,
        children: ChildRows::NONE,
    }
}

fn command(change: CatalogChange) -> CatalogCommand {
    CatalogCommand {
        expected: CatalogVersion::FIRST,
        change,
    }
}

fn create_child(parent: u128) -> CatalogCommand {
    command(CatalogChange::Create {
        id: id(NEW),
        facet: TagFacet::Theme,
        label: TagLabel::parse("Tình bà").unwrap(),
        description: None,
        parent: Some(id(parent)),
    })
}

fn refused(outcome: CatalogOutcome) -> CatalogRefusal {
    match outcome {
        CatalogOutcome::Refused(refusal) => refusal,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_child_is_created_only_under_an_active_root_and_keeps_its_parent() {
    let root = theme(GIA_DINH, "Gia đình");
    let accepted = decide_catalog_change(
        &create_child(GIA_DINH),
        &CatalogFacts {
            parent: Some(root.facts()),
            ..facts(None)
        },
    );
    let CatalogOutcome::Accepted(write) = accepted else {
        panic!("{accepted:?}");
    };
    let created = write.tag().unwrap();
    assert_eq!(
        (created.parent(), created.status()),
        (Some(id(GIA_DINH)), TagStatus::Active)
    );
    assert_eq!(
        write.slugs().len(),
        1,
        "one canonical slug in the shared namespace"
    );
    let child = theme(TINH_ME, "Tình mẹ").under(id(GIA_DINH)).unwrap();
    for (named, parent, expected) in [
        (GIA_DINH, None, TreeRefusal::UnknownTag(id(GIA_DINH))),
        (
            GIA_DINH,
            Some(tag(GIA_DINH, TagFacet::Form, "Gia đình", TagStatus::Active).facts()),
            TreeRefusal::ParentIsForm,
        ),
        (TINH_ME, Some(child.facts()), TreeRefusal::ParentIsChild),
        (
            GIA_DINH,
            Some(
                tag(
                    GIA_DINH,
                    TagFacet::Theme,
                    "Gia đình",
                    TagStatus::Retired { successor: None },
                )
                .facts(),
            ),
            TreeRefusal::ParentNotActive,
        ),
    ] {
        let got = refused(decide_catalog_change(
            &create_child(named),
            &CatalogFacts {
                parent,
                ..facts(None)
            },
        ));
        assert_eq!(got, CatalogRefusal::Tree(expected), "{parent:?}");
    }
    // A form never takes a parent; facts of another tag than the named parent fail closed.
    let form_child = command(CatalogChange::Create {
        id: id(NEW),
        facet: TagFacet::Form,
        label: TagLabel::parse("Thơ mới").unwrap(),
        description: None,
        parent: Some(id(GIA_DINH)),
    });
    assert_eq!(
        refused(decide_catalog_change(
            &form_child,
            &CatalogFacts {
                parent: Some(root.facts()),
                ..facts(None)
            }
        )),
        CatalogRefusal::Tree(TreeRefusal::FormUnderParent)
    );
    assert_eq!(
        refused(decide_catalog_change(
            &create_child(GIA_DINH),
            &CatalogFacts {
                parent: Some(theme(KY_UC, "Ký ức").facts()),
                ..facts(None)
            }
        )),
        CatalogRefusal::InvalidFacts
    );
}

#[test]
fn merges_and_retirements_follow_the_tree_rules_on_locked_rows() {
    let me = theme(TINH_ME, "Tình mẹ").under(id(GIA_DINH)).unwrap();
    let cha = theme(TINH_CHA, "Tình cha").under(id(GIA_DINH)).unwrap();
    let merge = |source: u128, target: u128| {
        command(CatalogChange::Merge {
            source: id(source),
            target: id(target),
        })
    };
    // Two children of one parent merge; the source keeps its row, slugs and parent.
    let accepted = decide_catalog_change(
        &merge(TINH_ME, TINH_CHA),
        &CatalogFacts {
            target: Some(cha.facts()),
            ..facts(Some(me.clone()))
        },
    );
    let CatalogOutcome::Accepted(write) = accepted else {
        panic!("{accepted:?}");
    };
    let merged = write.tag().unwrap();
    assert_eq!(
        (merged.status(), merged.parent(), merged.slug().as_str()),
        (
            TagStatus::Merged { into: id(TINH_CHA) },
            Some(id(GIA_DINH)),
            "tình-mẹ"
        )
    );
    assert!(write.slugs().is_empty());
    // Level, facet, children (history included) and activity are tree rules.
    let ky_uc = theme(KY_UC, "Ký ức");
    let gia_dinh = theme(GIA_DINH, "Gia đình");
    let tho = tag(THO, TagFacet::Form, "Thơ", TagStatus::Active);
    for (subject, target, children, expected) in [
        (
            me.clone(),
            ky_uc.facts(),
            ChildRows::NONE,
            MergeRefusal::OtherLevel,
        ),
        (
            gia_dinh.clone(),
            tho.facts(),
            ChildRows::NONE,
            MergeRefusal::OtherFacet,
        ),
        (
            gia_dinh.clone(),
            ky_uc.facts(),
            ChildRows {
                any: true,
                active: false,
            },
            MergeRefusal::SourceHasChildren,
        ),
        (
            ky_uc.clone(),
            tag(
                GIA_DINH,
                TagFacet::Theme,
                "Gia đình",
                TagStatus::Merged { into: id(THO) },
            )
            .facts(),
            ChildRows::NONE,
            MergeRefusal::TargetNotActive,
        ),
    ] {
        let target_id = target.id;
        let got = refused(decide_catalog_change(
            &merge(
                subject.id().as_uuid().as_u128(),
                target_id.as_uuid().as_u128(),
            ),
            &CatalogFacts {
                target: Some(target),
                children,
                ..facts(Some(subject))
            },
        ));
        assert_eq!(got, CatalogRefusal::Tree(TreeRefusal::Merge(expected)));
    }
    // A merged tag is terminal: no rename, alias, retirement or second merge.
    let gone = tag(
        TINH_ME,
        TagFacet::Theme,
        "Tình mẹ",
        TagStatus::Merged { into: id(TINH_CHA) },
    );
    let retire = command(CatalogChange::Retire {
        id: id(TINH_ME),
        successor: None,
    });
    assert_eq!(
        refused(decide_catalog_change(&retire, &facts(Some(gone)))),
        CatalogRefusal::Merged { into: id(TINH_CHA) }
    );
    // Retiring a root with an active child is refused; retired children do not block it.
    let retire_root = command(CatalogChange::Retire {
        id: id(GIA_DINH),
        successor: None,
    });
    assert_eq!(
        refused(decide_catalog_change(
            &retire_root,
            &CatalogFacts {
                children: ChildRows {
                    any: true,
                    active: true
                },
                ..facts(Some(gia_dinh.clone()))
            }
        )),
        CatalogRefusal::Tree(TreeRefusal::HasActiveChildren)
    );
    assert!(matches!(
        decide_catalog_change(
            &retire_root,
            &CatalogFacts {
                children: ChildRows {
                    any: true,
                    active: false
                },
                ..facts(Some(gia_dinh.clone()))
            }
        ),
        CatalogOutcome::Accepted(_)
    ));
    // Child facts that cannot exist fail closed.
    assert_eq!(
        refused(decide_catalog_change(
            &retire_root,
            &CatalogFacts {
                children: ChildRows {
                    any: false,
                    active: true
                },
                ..facts(Some(gia_dinh))
            }
        )),
        CatalogRefusal::InvalidFacts
    );
}

#[test]
fn public_tags_show_a_merged_author_tag_as_its_chain_end_once() {
    // The author chose Ký ức and Gia đình; Ký ức was merged into Kỷ niệm, which was merged into
    // Gia đình: the reader sees Gia đình once. A chain ending at a retired tag shows nothing.
    let ky_uc = tag(
        KY_UC,
        TagFacet::Theme,
        "Ký ức",
        TagStatus::Merged { into: id(11) },
    );
    let ky_niem = tag(
        11,
        TagFacet::Theme,
        "Kỷ niệm",
        TagStatus::Merged { into: id(GIA_DINH) },
    );
    let gia_dinh = theme(GIA_DINH, "Gia đình");
    let snapshot =
        MetadataSnapshot::capture(WorkTags::restore(None, vec![id(KY_UC), id(GIA_DINH)]).unwrap());
    let catalog = vec![ky_uc.clone(), ky_niem.clone(), gia_dinh.clone()];
    let shown: Vec<TagId> = public_tags(&snapshot, &catalog)
        .unwrap()
        .iter()
        .map(|t| t.id())
        .collect();
    assert_eq!(shown, [id(GIA_DINH)]);
    // The author's draft still shows what they chose (the merged tag as stored).
    let draft: Vec<TagId> = draft_tags(snapshot.tags(), &catalog)
        .unwrap()
        .iter()
        .map(|t| t.id())
        .collect();
    assert_eq!(draft, [id(KY_UC), id(GIA_DINH)]);
    let retired_end = vec![
        ky_uc.clone(),
        tag(
            11,
            TagFacet::Theme,
            "Kỷ niệm",
            TagStatus::Retired { successor: None },
        ),
        gia_dinh,
    ];
    let only_ky_uc = MetadataSnapshot::capture(WorkTags::restore(None, vec![id(KY_UC)]).unwrap());
    assert!(public_tags(&only_ky_uc, &retired_end).unwrap().is_empty());
    // A chain whose target row is missing is corruption.
    assert_eq!(public_tags(&only_ky_uc, &[ky_uc]), Err(CatalogIntegrity));
}

#[test]
fn a_merged_tag_stays_on_a_draft_but_is_never_added_and_its_slugs_follow_the_merge() {
    let author = PrincipalId::from_uuid(Uuid::from_u128(7));
    let merged = tag(
        KY_UC,
        TagFacet::Theme,
        "Ký ức",
        TagStatus::Merged { into: id(GIA_DINH) },
    );
    let facts = |current: &[TagId]| WorkTagFacts {
        owner: author,
        standing: Standing::Active,
        version: MetadataVersion::FIRST,
        current: WorkTags::restore(None, current.to_vec()).unwrap(),
        catalog: vec![merged.facts()],
    };
    let change = TagChange::new(
        MetadataVersion::FIRST,
        TagSelection::new(None, &[id(KY_UC)]).unwrap(),
    );
    assert_eq!(
        decide_tag_change(author, &change, Some(&facts(&[]))),
        TagOutcome::Refused(TagRefusal::RetiredTag {
            tag: id(KY_UC),
            successor: Some(id(GIA_DINH)),
        })
    );
    assert!(matches!(
        decide_tag_change(author, &change, Some(&facts(&[id(KY_UC)]))),
        TagOutcome::Accepted(_)
    ));
    let slug = TagSlug::parse("ký-ức").unwrap();
    let holder = SlugHolder {
        tag: id(KY_UC),
        kind: SlugKind::Canonical,
    };
    assert_eq!(
        resolve_slug(&slug, Some(holder), Some(&merged)),
        Ok(SlugResolution::Merged(&merged))
    );
    // A row that names itself as its merge target is never restored.
    let label = TagLabel::parse("Ký ức").unwrap();
    assert_eq!(
        CatalogTag::restore(
            id(KY_UC),
            TagFacet::Theme,
            label.clone(),
            label.slug(),
            None,
            TagStatus::Merged { into: id(KY_UC) },
        ),
        None
    );
}

#[test]
fn catalog_cursors_round_trip_and_belong_to_their_scope() {
    let position = CatalogPosition {
        facet: TagFacet::Theme,
        slug: TagSlug::parse("tình-mẹ").unwrap(),
        id: id(TINH_ME),
    };
    let scopes = [
        CatalogScope::Roots { facet: None },
        CatalogScope::Roots {
            facet: Some(TagFacet::Theme),
        },
        CatalogScope::Children {
            parent: id(GIA_DINH),
        },
    ];
    for scope in scopes {
        let raw = CatalogCursor::new(scope, position.clone()).encode();
        assert!(
            raw.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        let decoded = CatalogCursor::decode(&raw, scope).unwrap();
        assert_eq!((decoded.scope(), decoded.after()), (scope, &position));
        for other in scopes.iter().filter(|s| **s != scope) {
            assert_eq!(
                CatalogCursor::decode(&raw, *other),
                Err(CatalogCursorError::Malformed),
                "{scope:?} → {other:?}"
            );
        }
        // Another parent is another list; uppercase hex is not the canonical spelling.
        assert!(CatalogCursor::decode(&raw, CatalogScope::Children { parent: id(KY_UC) }).is_err());
        assert!(CatalogCursor::decode(&raw.to_uppercase(), scope).is_err());
    }
    // A form position cannot continue a branch or a theme-only list.
    let form = CatalogPosition {
        facet: TagFacet::Form,
        slug: TagSlug::parse("thơ").unwrap(),
        id: id(THO),
    };
    let forms = CatalogCursor::new(CatalogScope::Roots { facet: None }, form).encode();
    assert!(CatalogCursor::decode(&forms, CatalogScope::Roots { facet: None }).is_ok());
    // The catalog order compares the folded label before the slug (`ma` < `mà` < `má`).
    let order: Vec<TagSlug> = {
        let mut tags = [theme(3, "má"), theme(2, "mà"), theme(1, "ma")];
        tags.sort_by_cached_key(catalog_order);
        tags.iter().map(|t| t.slug().clone()).collect()
    };
    assert_eq!(
        order.iter().map(TagSlug::as_str).collect::<Vec<_>>(),
        ["ma", "mà", "má"]
    );
}
