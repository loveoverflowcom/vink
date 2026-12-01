//! Taxonomy V2 tree and author-slot rules (#735 AC-03). Expected values are written by hand from
//! Q02/Q03/Q05/Q16/Q20–Q22 and the Epic #734 edge cases, never computed by the code under test.
use uuid::Uuid;

use super::*;
use crate::domain::document::{Document, DocumentFormat, TitledDocument};
use crate::domain::ids::{PrincipalId, TagId};
use crate::domain::principal::Standing;
use crate::domain::revision::submission_issues;

fn id(n: u128) -> TagId {
    TagId::from_uuid(Uuid::from_u128(n))
}

fn form(n: u128) -> TreeNode {
    TreeNode {
        id: id(n),
        facet: TagFacet::Form,
        parent: None,
        state: TagState::Active,
    }
}

fn root(n: u128) -> TreeNode {
    TreeNode {
        id: id(n),
        facet: TagFacet::Theme,
        parent: None,
        state: TagState::Active,
    }
}

fn child(n: u128, parent: u128) -> TreeNode {
    TreeNode {
        parent: Some(id(parent)),
        ..root(n)
    }
}

fn with(node: TreeNode, state: TagState) -> TreeNode {
    TreeNode { state, ..node }
}

fn retired(node: TreeNode) -> TreeNode {
    with(node, TagState::Retired { successor: None })
}

fn tree(nodes: &[TreeNode]) -> CatalogTree {
    CatalogTree::restore(nodes.to_vec()).unwrap()
}

// Illustrative catalog from the Epic (not seeded data): Thơ is a form; Ký ức and Gia đình are
// roots; Tình mẹ and Tình cha are children of Gia đình.
const THO: u128 = 1;
const KY_UC: u128 = 10;
const GIA_DINH: u128 = 20;
const TINH_ME: u128 = 21;
const TINH_CHA: u128 = 22;

fn epic() -> Vec<TreeNode> {
    vec![
        form(THO),
        root(KY_UC),
        root(GIA_DINH),
        child(TINH_ME, GIA_DINH),
        child(TINH_CHA, GIA_DINH),
    ]
}

#[test]
fn v1_rows_lift_as_forms_and_roots() {
    let facts = |facet, status| TagFacts {
        id: id(5),
        facet,
        status,
        parent: None,
    };
    let lifted = TreeNode::lift(facts(TagFacet::Theme, TagStatus::Active));
    assert_eq!(lifted.level(), TagLevel::Root);
    assert_eq!(lifted.state, TagState::Active);
    let retired = TagStatus::Retired {
        successor: Some(id(6)),
    };
    let lifted = TreeNode::lift(facts(TagFacet::Form, retired));
    assert_eq!(lifted.level(), TagLevel::Form);
    assert_eq!(
        lifted.state,
        TagState::Retired {
            successor: Some(id(6))
        }
    );
}

#[test]
fn restore_refuses_every_unlawful_placement() {
    use TreeIntegrity::*;
    let restore = |nodes: Vec<TreeNode>| CatalogTree::restore(nodes);
    let form_child = TreeNode {
        parent: Some(id(KY_UC)),
        ..form(2)
    };
    let cases: Vec<(&str, Vec<TreeNode>, TreeIntegrity)> = vec![
        (
            "form with a parent",
            vec![root(KY_UC), form_child],
            FormHasParent(id(2)),
        ),
        ("self parent", vec![child(30, 30)], SelfParent(id(30))),
        (
            "unknown parent",
            vec![child(30, 99)],
            UnknownParent {
                child: id(30),
                parent: id(99),
            },
        ),
        (
            "form as parent",
            vec![form(THO), child(30, THO)],
            FormParent {
                child: id(30),
                parent: id(THO),
            },
        ),
        (
            "parent is a child (third level)",
            vec![root(GIA_DINH), child(TINH_ME, GIA_DINH), child(30, TINH_ME)],
            ParentIsChild {
                child: id(30),
                parent: id(TINH_ME),
            },
        ),
        (
            "two themes as each other's parent",
            vec![child(30, 31), child(31, 30)],
            Cycle {
                child: id(30),
                parent: id(31),
            },
        ),
        (
            "one child, two parents",
            vec![
                root(KY_UC),
                root(GIA_DINH),
                child(30, KY_UC),
                child(30, GIA_DINH),
            ],
            MultipleParents(id(30)),
        ),
        (
            "same row twice",
            vec![root(KY_UC), root(KY_UC)],
            DuplicateNode(id(KY_UC)),
        ),
        (
            "active child under a retired root",
            vec![retired(root(GIA_DINH)), child(TINH_ME, GIA_DINH)],
            InactiveParent {
                child: id(TINH_ME),
                parent: id(GIA_DINH),
            },
        ),
        (
            // The root sorts first, so its own merge is reported before the child's placement.
            "merged root that has a child",
            vec![
                with(root(GIA_DINH), TagState::Merged { into: id(KY_UC) }),
                root(KY_UC),
                retired(child(TINH_ME, GIA_DINH)),
            ],
            InvalidMerge {
                tag: id(GIA_DINH),
                target: id(KY_UC),
            },
        ),
        (
            "child merged into a child of another root",
            vec![
                root(KY_UC),
                root(GIA_DINH),
                child(11, KY_UC),
                with(child(TINH_ME, GIA_DINH), TagState::Merged { into: id(11) }),
            ],
            InvalidMerge {
                tag: id(TINH_ME),
                target: id(11),
            },
        ),
        (
            "root merged into a child",
            vec![
                with(root(KY_UC), TagState::Merged { into: id(TINH_ME) }),
                root(GIA_DINH),
                child(TINH_ME, GIA_DINH),
            ],
            InvalidMerge {
                tag: id(KY_UC),
                target: id(TINH_ME),
            },
        ),
        (
            "merge cycle",
            vec![
                with(root(KY_UC), TagState::Merged { into: id(GIA_DINH) }),
                with(root(GIA_DINH), TagState::Merged { into: id(KY_UC) }),
            ],
            MergeCycle(id(KY_UC)),
        ),
        (
            "successor of another facet",
            vec![
                form(THO),
                with(
                    root(KY_UC),
                    TagState::Retired {
                        successor: Some(id(THO)),
                    },
                ),
            ],
            InvalidSuccessor {
                tag: id(KY_UC),
                successor: id(THO),
            },
        ),
    ];
    for (name, nodes, expected) in cases {
        assert_eq!(restore(nodes), Err(expected), "{name}");
    }
    // Lawful shapes: retired child under an active or retired root, merged sibling children.
    assert!(restore(epic()).is_ok());
    assert!(
        restore(vec![
            retired(root(GIA_DINH)),
            retired(child(TINH_ME, GIA_DINH))
        ])
        .is_ok()
    );
    let siblings = vec![
        root(GIA_DINH),
        child(TINH_ME, GIA_DINH),
        with(
            child(TINH_CHA, GIA_DINH),
            TagState::Merged { into: id(TINH_ME) },
        ),
    ];
    assert!(restore(siblings).is_ok());
}

#[test]
fn children_are_added_only_under_an_active_root() {
    use TreeRefusal::*;
    let mut nodes = epic();
    nodes.push(retired(root(30)));
    let base = tree(&nodes);
    let add = |n: u128, facet, parent: Option<u128>| {
        decide_tree_change(
            &base,
            &TreeChange::Add {
                id: id(n),
                facet,
                parent: parent.map(id),
            },
        )
    };
    let theme = TagFacet::Theme;
    assert_eq!(add(40, theme, Some(THO)), Err(ParentIsForm));
    assert_eq!(add(40, theme, Some(TINH_ME)), Err(ParentIsChild));
    assert_eq!(add(40, theme, Some(30)), Err(ParentNotActive));
    assert_eq!(add(40, theme, Some(99)), Err(UnknownTag(id(99))));
    assert_eq!(
        add(40, TagFacet::Form, Some(GIA_DINH)),
        Err(FormUnderParent)
    );
    assert_eq!(add(TINH_ME, theme, Some(GIA_DINH)), Err(TagIdTaken));
    let next = add(40, theme, Some(KY_UC)).unwrap();
    assert_eq!(
        next.node(id(40)).unwrap().level(),
        TagLevel::Child { parent: id(KY_UC) }
    );
    // Roots and forms stay flat.
    let next = add(41, TagFacet::Form, None).unwrap();
    assert_eq!(next.node(id(41)).unwrap().level(), TagLevel::Form);
}

#[test]
fn merges_need_two_active_identities_of_one_facet_and_level() {
    use MergeRefusal::*;
    let mut nodes = epic();
    nodes.extend([
        form(2),
        root(30),
        retired(root(31)),
        root(40),
        retired(child(41, 40)),
        root(50),
        child(51, 50),
    ]);
    let base = tree(&nodes);
    let merge = |source: u128, target: u128| {
        decide_tree_change(
            &base,
            &TreeChange::Merge {
                source: id(source),
                target: id(target),
            },
        )
    };
    let refused = |r| Err(TreeRefusal::Merge(r));
    assert_eq!(merge(KY_UC, KY_UC), refused(SameTag));
    assert_eq!(merge(31, KY_UC), refused(SourceNotActive));
    assert_eq!(merge(KY_UC, 31), refused(TargetNotActive));
    assert_eq!(merge(THO, KY_UC), refused(OtherFacet));
    assert_eq!(merge(KY_UC, TINH_ME), refused(OtherLevel));
    assert_eq!(merge(TINH_ME, 51), refused(OtherParent));
    // Any child row counts, retired included: the root once had a child.
    assert_eq!(merge(40, KY_UC), refused(SourceHasChildren));
    assert_eq!(merge(GIA_DINH, KY_UC), refused(SourceHasChildren));
    assert_eq!(merge(99, KY_UC), Err(TreeRefusal::UnknownTag(id(99))));
    // An empty root joins a root that has children; siblings and forms merge.
    let next = merge(30, GIA_DINH).unwrap();
    assert_eq!(next.resolve(id(30)), Resolution::Active(id(GIA_DINH)));
    assert_eq!(next.children(id(GIA_DINH)).count(), 2);
    assert!(merge(TINH_CHA, TINH_ME).is_ok());
    assert!(merge(2, THO).is_ok());
}

#[test]
fn merge_chains_resolve_to_one_identity_and_retiring_it_retires_every_old_path() {
    let base = tree(&[root(1), root(2), root(3)]);
    let apply = |t: &CatalogTree, change| decide_tree_change(t, &change).unwrap();
    let after_first = apply(
        &base,
        TreeChange::Merge {
            source: id(1),
            target: id(2),
        },
    );
    let after_second = apply(
        &after_first,
        TreeChange::Merge {
            source: id(2),
            target: id(3),
        },
    );
    for n in [1, 2, 3] {
        assert_eq!(
            after_second.resolve(id(n)),
            Resolution::Active(id(3)),
            "{n}"
        );
    }
    // A merged identity is never active again: it cannot be a merge source or target.
    let again = decide_tree_change(
        &after_second,
        &TreeChange::Merge {
            source: id(3),
            target: id(1),
        },
    );
    assert_eq!(
        again,
        Err(TreeRefusal::Merge(MergeRefusal::TargetNotActive))
    );
    let retired = apply(
        &after_second,
        TreeChange::Retire {
            id: id(3),
            successor: None,
        },
    );
    for n in [1, 2, 3] {
        assert_eq!(retired.resolve(id(n)), Resolution::Retired(id(3)), "{n}");
    }
    assert_eq!(retired.resolve(id(9)), Resolution::Unknown);
    // Identities, and therefore slugs and snapshots naming them, stay in the tree.
    assert_eq!(retired.len(), 3);
}

#[test]
fn retire_is_blocked_by_active_children_and_reassigns_nothing() {
    use TreeRefusal::*;
    let mut nodes = epic();
    nodes.push(retired(root(30)));
    let base = tree(&nodes);
    let retire = |t: &CatalogTree, n: u128, successor: Option<u128>| {
        decide_tree_change(
            t,
            &TreeChange::Retire {
                id: id(n),
                successor: successor.map(id),
            },
        )
    };
    assert_eq!(retire(&base, GIA_DINH, None), Err(HasActiveChildren));
    assert_eq!(retire(&base, 30, None), Err(NotActive));
    let invalid = |e| Err(InvalidSuccessor(e));
    assert_eq!(
        retire(&base, KY_UC, Some(KY_UC)),
        invalid(SuccessorError::SelfReference)
    );
    assert_eq!(
        retire(&base, KY_UC, Some(99)),
        invalid(SuccessorError::Unknown)
    );
    assert_eq!(
        retire(&base, KY_UC, Some(30)),
        invalid(SuccessorError::Retired)
    );
    assert_eq!(
        retire(&base, KY_UC, Some(THO)),
        invalid(SuccessorError::OtherFacet)
    );
    // Retire the children first; then the parent. The successor is only a hint.
    let step = retire(&base, TINH_ME, None).unwrap();
    let step = retire(&step, TINH_CHA, None).unwrap();
    let done = retire(&step, GIA_DINH, Some(KY_UC)).unwrap();
    assert_eq!(
        done.resolve(id(GIA_DINH)),
        Resolution::Retired(id(GIA_DINH))
    );
    assert_eq!(done.resolve(id(TINH_ME)), Resolution::Retired(id(TINH_ME)));
}

#[test]
fn catalog_children_share_the_slug_namespace_and_keep_identity_on_rename() {
    let label = |raw| TagLabel::parse(raw).unwrap();
    let row = |n: u128, raw| {
        let l = label(raw);
        CatalogTag::restore(
            id(n),
            TagFacet::Theme,
            l.clone(),
            l.slug(),
            None,
            TagStatus::Active,
        )
        .unwrap()
    };
    let me = row(TINH_ME, "Tình mẹ").under(id(GIA_DINH)).unwrap();
    assert_eq!(me.parent(), Some(id(GIA_DINH)));
    assert_eq!(me.facts().parent, Some(id(GIA_DINH)));
    // A form never sits under a parent, and no theme under itself.
    let l = label("Thơ");
    let tho = CatalogTag::restore(
        id(THO),
        TagFacet::Form,
        l.clone(),
        l.slug(),
        None,
        TagStatus::Active,
    )
    .unwrap();
    assert_eq!(tho.under(id(GIA_DINH)), None);
    assert_eq!(row(30, "Mùa").under(id(30)), None);
    // Rename keeps the identity and the parent (Q20).
    let facts = CatalogFacts {
        can_curate: true,
        version: CatalogVersion::FIRST,
        subject: Some(me.clone()),
        slug_holder: None,
        successor: None,
        parent: None,
        target: None,
        children: ChildRows::NONE,
    };
    let rename = CatalogCommand {
        expected: CatalogVersion::FIRST,
        change: CatalogChange::Rename {
            id: id(TINH_ME),
            label: label("Tình mẫu tử"),
        },
    };
    let CatalogOutcome::Accepted(write) = decide_catalog_change(&rename, &facts) else {
        panic!("rename refused");
    };
    let renamed = write.tag().unwrap();
    assert_eq!(
        (renamed.id(), renamed.parent()),
        (id(TINH_ME), Some(id(GIA_DINH)))
    );
    // One namespace: a new root cannot take a slug a child holds.
    let create = CatalogCommand {
        expected: CatalogVersion::FIRST,
        change: CatalogChange::Create {
            id: id(60),
            facet: TagFacet::Theme,
            label: label("TÌNH MẸ"),
            description: None,
            parent: None,
        },
    };
    let taken = CatalogFacts {
        subject: None,
        slug_holder: Some(SlugHolder {
            tag: id(TINH_ME),
            kind: SlugKind::Canonical,
        }),
        ..facts
    };
    assert_eq!(
        decide_catalog_change(&create, &taken),
        CatalogOutcome::Refused(CatalogRefusal::SlugTaken {
            holder: id(TINH_ME)
        })
    );
}

fn author() -> PrincipalId {
    PrincipalId::from_uuid(Uuid::from_u128(0xa))
}

fn facts_for(catalog: &[TreeNode], current: WorkTags) -> WorkTagFacts {
    WorkTagFacts {
        owner: author(),
        standing: Standing::Active,
        version: MetadataVersion::FIRST,
        current,
        catalog: catalog
            .iter()
            .map(|n| TagFacts {
                id: n.id,
                facet: n.facet,
                status: match n.state {
                    TagState::Active => TagStatus::Active,
                    TagState::Retired { successor } => TagStatus::Retired { successor },
                    TagState::Merged { .. } => unreachable!("V1 facts carry no merge"),
                },
                parent: n.parent,
            })
            .collect(),
    }
}

fn save(form: Option<u128>, themes: &[u128], facts: &WorkTagFacts) -> TagOutcome {
    let themes: Vec<TagId> = themes.iter().map(|n| id(*n)).collect();
    let selection = TagSelection::new(form.map(id), &themes).unwrap();
    decide_tag_change(
        author(),
        &TagChange::new(MetadataVersion::FIRST, selection),
        Some(facts),
    )
}

#[test]
fn authors_choose_root_themes_only_and_keep_their_order() {
    let mut catalog = epic();
    catalog.extend([root(30), root(40), retired(root(50))]);
    let facts = facts_for(&catalog, WorkTags::EMPTY);
    // 0–1 form, 0–3 roots, author order kept.
    for (form, themes) in [
        (None, vec![]),
        (Some(THO), vec![]),
        (None, vec![40, KY_UC]),
        (Some(THO), vec![30, GIA_DINH, KY_UC]),
    ] {
        let TagOutcome::Accepted(write) = save(form, &themes, &facts) else {
            panic!("refused {form:?} {themes:?}");
        };
        assert_eq!(write.tags().form(), form.map(id));
        let expected: Vec<TagId> = themes.iter().map(|n| id(*n)).collect();
        assert_eq!(write.tags().themes(), expected.as_slice());
    }
    let refused = |r| TagOutcome::Refused(r);
    // A child chosen by the author, wherever it appears in the list.
    assert_eq!(
        save(None, &[KY_UC, TINH_ME], &facts),
        refused(TagRefusal::ChildTheme {
            tag: id(TINH_ME),
            parent: id(GIA_DINH)
        })
    );
    // A child in the form slot is first a facet error.
    assert_eq!(
        save(Some(TINH_ME), &[], &facts),
        refused(TagRefusal::WrongFacet {
            tag: id(TINH_ME),
            slot: TagFacet::Form
        })
    );
    assert_eq!(
        save(None, &[KY_UC, GIA_DINH, 30, 40], &facts),
        refused(TagRefusal::TooManyThemes)
    );
    assert_eq!(
        save(None, &[50], &facts),
        refused(TagRefusal::RetiredTag {
            tag: id(50),
            successor: None
        })
    );
    // An inferred parent never takes an author slot: the author's three roots stay three even
    // when AI later attaches a child of a fourth root (see enrichment tests).
    assert_eq!(MAX_THEMES_PER_WORK, 3);
}

#[test]
fn public_projection_fails_closed_on_a_child_in_an_author_slot() {
    let label = TagLabel::parse("Tình mẹ").unwrap();
    let me = CatalogTag::restore(
        id(TINH_ME),
        TagFacet::Theme,
        label.clone(),
        label.slug(),
        None,
        TagStatus::Active,
    )
    .unwrap()
    .under(id(GIA_DINH))
    .unwrap();
    let snapshot = MetadataSnapshot::capture(WorkTags::restore(None, vec![id(TINH_ME)]).unwrap());
    let catalog = [me];
    assert_eq!(public_tags(&snapshot, &catalog), Err(CatalogIntegrity));
    assert_eq!(draft_tags(snapshot.tags(), &catalog), Err(CatalogIntegrity));
}

#[test]
fn submission_rules_still_accept_hash_characters_in_both_formats() {
    // `#` stays the author's text (Q01): no parser, no extraction, the current validator decides.
    let cases = [
        (DocumentFormat::Default, Some("Mẹ"), "#thơ #mẹ\n#123 a#b ##"),
        (
            DocumentFormat::Markdown,
            None,
            "# Mẹ\n\nĐoạn có #thơ và #mẹ.\n\n## Khổ #2",
        ),
    ];
    for (format, title, source) in cases {
        let content =
            TitledDocument::author(Document::new(format, source).unwrap(), title).unwrap();
        assert!(submission_issues(&content).is_empty(), "{format:?}");
    }
    // The validator is unchanged, not bypassed: a hash-only body is still missing a body.
    let bare = TitledDocument::author(
        Document::new(DocumentFormat::Markdown, "# Mẹ\n\n#").unwrap(),
        None,
    )
    .unwrap();
    assert!(submission_issues(&bare).body_missing);
}
