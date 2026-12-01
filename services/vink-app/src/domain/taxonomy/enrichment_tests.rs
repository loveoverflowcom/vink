//! Per-revision AI/Admin sources and the discovery projection (#735 AC-04). Expected sets are
//! written by hand from Q06–Q13/Q17–Q19 and the Epic #734 edge cases; the exhaustive check uses a
//! set-based restatement, not the production loop.
use std::collections::BTreeSet;

use uuid::Uuid;

use super::*;
use crate::domain::document::{Document, DocumentFormat, TitledDocument};
use crate::domain::ids::{RevisionId, TagId};
use crate::domain::revision::{ContentHash, submission_issues};

fn id(n: u128) -> TagId {
    TagId::from_uuid(Uuid::from_u128(n))
}

fn ids(ns: &[u128]) -> Vec<TagId> {
    ns.iter().map(|n| id(*n)).collect()
}

fn revision(n: u128) -> RevisionId {
    RevisionId::from_uuid(Uuid::from_u128(0x5000 + n))
}

fn node(n: u128, facet: TagFacet, parent: Option<u128>, state: TagState) -> TreeNode {
    TreeNode {
        id: id(n),
        facet,
        parent: parent.map(id),
        state,
    }
}

const ACTIVE: TagState = TagState::Active;
const RETIRED: TagState = TagState::Retired { successor: None };

// Illustrative catalog (Epic #734), not seeded data.
const THO: u128 = 1;
const KY_UC: u128 = 10;
const KY_NIEM: u128 = 11; // child of Ký ức
const GIA_DINH: u128 = 20;
const TINH_ME: u128 = 21; // child of Gia đình
const TINH_CHA: u128 = 22;
const ANH_EM: u128 = 23;
const ONG_BA: u128 = 24;
const CON_CHAU: u128 = 25;
const MA: u128 = 26; // "ma" and "má" share a search key, never an identity
const MA_ACUTE: u128 = 27;
const ME_HIEN: u128 = 28; // merged into Tình mẹ
const DONG_HO: u128 = 29; // retired child
const MUA: u128 = 30; // a root nobody picked

fn catalog() -> CatalogTree {
    let theme = TagFacet::Theme;
    let gd = Some(GIA_DINH);
    CatalogTree::restore(vec![
        node(THO, TagFacet::Form, None, ACTIVE),
        node(KY_UC, theme, None, ACTIVE),
        node(KY_NIEM, theme, Some(KY_UC), ACTIVE),
        node(GIA_DINH, theme, None, ACTIVE),
        node(TINH_ME, theme, gd, ACTIVE),
        node(TINH_CHA, theme, gd, ACTIVE),
        node(ANH_EM, theme, gd, ACTIVE),
        node(ONG_BA, theme, gd, ACTIVE),
        node(CON_CHAU, theme, gd, ACTIVE),
        node(MA, theme, gd, ACTIVE),
        node(MA_ACUTE, theme, gd, ACTIVE),
        node(ME_HIEN, theme, gd, TagState::Merged { into: id(TINH_ME) }),
        node(DONG_HO, theme, gd, RETIRED),
        node(MUA, theme, None, ACTIVE),
    ])
    .unwrap()
}

fn ai(state: &RevisionClassification, labels: &[u128]) -> AiOutcome {
    decide_ai_result(
        state,
        &AiResult {
            revision: state.revision(),
            generation: state.allowed(),
            response: AiResponse::Labels(ids(labels)),
        },
        &catalog(),
    )
}

/// Applies an accepted AI write the way an adapter stores it.
fn store_ai(state: &RevisionClassification, write: &AiWrite) -> RevisionClassification {
    RevisionClassification::restore(
        state.revision(),
        state.allowed(),
        write.children().to_vec(),
        Some(write.generation()),
        state.overrides().to_vec(),
        state.override_version(),
    )
    .unwrap()
}

fn with_ai(state: &RevisionClassification, labels: &[u128]) -> RevisionClassification {
    match ai(state, labels) {
        AiOutcome::Replaced(write) => store_ai(state, &write),
        other => panic!("AI result not applied: {other:?}"),
    }
}

fn command(state: &RevisionClassification, n: u128, kind: OverrideKind) -> OverrideCommand {
    OverrideCommand {
        revision: state.revision(),
        expected: state.override_version(),
        tag: id(n),
        kind,
    }
}

fn admin_on(
    tree: &CatalogTree,
    state: &RevisionClassification,
    n: u128,
    kind: OverrideKind,
) -> RevisionClassification {
    match decide_override(true, state, &command(state, n, kind), tree) {
        OverrideOutcome::Accepted(write) => RevisionClassification::restore(
            state.revision(),
            state.allowed(),
            state.ai().to_vec(),
            state.ai_generation(),
            write.overrides().to_vec(),
            write.version(),
        )
        .unwrap(),
        other => panic!("override refused: {other:?}"),
    }
}

fn admin(state: &RevisionClassification, n: u128, kind: OverrideKind) -> RevisionClassification {
    admin_on(&catalog(), state, n, kind)
}

fn author(form: Option<u128>, roots: &[u128]) -> WorkTags {
    WorkTags::restore(form.map(id), ids(roots)).unwrap()
}

fn project(tags: &WorkTags, state: &RevisionClassification) -> Classification {
    classify(tags, state, &catalog(), AiVisibility::Shown).unwrap()
}

fn children(state: &RevisionClassification) -> Vec<TagId> {
    project(&WorkTags::EMPTY, state).children().to_vec()
}

fn sorted(ns: &[u128]) -> Vec<TagId> {
    let mut v = ids(ns);
    v.sort();
    v
}

#[test]
fn ai_success_replaces_the_whole_set_with_zero_to_five_children() {
    let empty = RevisionClassification::new(revision(1));
    // One child, then five: each success replaces the previous set.
    let one = with_ai(&empty, &[TINH_ME]);
    assert_eq!(one.ai(), ids(&[TINH_ME]).as_slice());
    let five = with_ai(
        &one.rerun().unwrap(),
        &[TINH_CHA, ANH_EM, ONG_BA, CON_CHAU, KY_NIEM],
    );
    assert_eq!(
        five.ai(),
        ids(&[TINH_CHA, ANH_EM, ONG_BA, CON_CHAU, KY_NIEM]).as_slice()
    );
    assert!(!five.ai().contains(&id(TINH_ME)));
    // A valid empty answer clears the AI set.
    let cleared = with_ai(&five.rerun().unwrap(), &[]);
    assert!(cleared.ai().is_empty());
    // Six distinct children: the response is invalid and the previous set stays.
    let six = [TINH_ME, TINH_CHA, ANH_EM, ONG_BA, CON_CHAU, KY_NIEM];
    let next = five.rerun().unwrap();
    assert_eq!(ai(&next, &six), AiOutcome::Kept(AiFailure::TooManyChildren));
    // Six raw identities, but Mẹ hiền is merged into Tình mẹ: five distinct after
    // canonicalisation. Dropping canonicalisation would refuse this response.
    let raw = [ME_HIEN, TINH_ME, TINH_CHA, ANH_EM, ONG_BA, CON_CHAU];
    let AiOutcome::Replaced(write) = ai(&next, &raw) else {
        panic!("canonical duplicates must count once");
    };
    let canonical = [TINH_ME, TINH_CHA, ANH_EM, ONG_BA, CON_CHAU];
    assert_eq!(write.children(), ids(&canonical).as_slice());
    // More raw references than twice the bound is malformed before any lookup.
    let flood = [TINH_ME; MAX_AI_REFS + 1];
    assert_eq!(ai(&next, &flood), AiOutcome::Kept(AiFailure::TooManyRefs));
}

#[test]
fn failures_invalid_answers_and_stale_generations_change_nothing() {
    let tree = catalog();
    let base = with_ai(&RevisionClassification::new(revision(1)), &[TINH_ME]);
    let base = admin(&base, KY_NIEM, OverrideKind::Add);
    let next = base.rerun().unwrap();
    let result = |generation, response| AiResult {
        revision: next.revision(),
        generation,
        response,
    };
    let open = next.allowed();
    for (response, failure) in [
        (AiResponse::Timeout, AiFailure::Timeout),
        (AiResponse::ProviderError, AiFailure::Provider),
        (AiResponse::Malformed, AiFailure::Malformed),
        (
            AiResponse::Labels(ids(&[GIA_DINH])),
            AiFailure::NotAllowed(id(GIA_DINH)),
        ),
        (
            AiResponse::Labels(ids(&[THO])),
            AiFailure::NotAllowed(id(THO)),
        ),
        (
            AiResponse::Labels(ids(&[DONG_HO])),
            AiFailure::NotAllowed(id(DONG_HO)),
        ),
        (
            AiResponse::Labels(ids(&[99])),
            AiFailure::NotAllowed(id(99)),
        ),
    ] {
        assert_eq!(
            decide_ai_result(&next, &result(open, response), &tree),
            AiOutcome::Kept(failure)
        );
    }
    // The previous valid set and the override still project.
    assert_eq!(children(&next), sorted(&[TINH_ME, KY_NIEM]));
    // Older generation, and the open generation once it has written: stale.
    let old = base.allowed();
    let labels = AiResponse::Labels(ids(&[TINH_CHA]));
    assert_eq!(
        decide_ai_result(&next, &result(old, labels.clone()), &tree),
        AiOutcome::Stale { allowed: open }
    );
    let written = with_ai(&next, &[TINH_CHA]);
    assert_eq!(
        decide_ai_result(&written, &result(open, labels.clone()), &tree),
        AiOutcome::Stale { allowed: open }
    );
    // Another revision's result never lands here.
    let foreign = AiResult {
        revision: revision(2),
        generation: open,
        response: labels,
    };
    assert_eq!(
        decide_ai_result(&next, &foreign, &tree),
        AiOutcome::InvalidFacts
    );
    // A rerun opens the next generation and keeps the AI set and the overrides.
    assert_eq!(next.ai(), base.ai());
    assert_eq!(next.overrides(), base.overrides());
    assert_eq!(next.override_version(), base.override_version());
}

#[test]
fn ai_may_pick_a_child_of_a_root_the_author_did_not_choose() {
    // The Epic's example: the author picks Ký ức; AI attaches Tình mẹ under Gia đình.
    let tags = author(Some(THO), &[KY_UC]);
    let before = MetadataDigest::of(&tags);
    let state = with_ai(&RevisionClassification::new(revision(1)), &[TINH_ME]);
    let view = project(&tags, &state);
    assert_eq!(view.form(), Some(id(THO)));
    assert_eq!(view.roots(), ids(&[KY_UC]).as_slice());
    assert_eq!(view.children(), ids(&[TINH_ME]).as_slice());
    assert_eq!(view.parents(), ids(&[GIA_DINH]).as_slice());
    // Searching Gia đình finds the work (once); Ký ức still finds it; Mùa does not.
    for (filter, hit) in [
        (GIA_DINH, true),
        (TINH_ME, true),
        (KY_UC, true),
        (THO, true),
        (TINH_CHA, false),
        (MUA, false),
    ] {
        assert_eq!(view.matches(id(filter)), hit, "{filter}");
    }
    // The desk still records only the author's choice.
    assert_eq!(tags.themes(), ids(&[KY_UC]).as_slice());
    assert_eq!(MetadataDigest::of(&tags), before);
}

#[test]
fn admin_add_exclude_and_clear_one_canonical_group_per_command() {
    let tree = catalog();
    let five = [TINH_ME, TINH_CHA, ANH_EM, ONG_BA, CON_CHAU];
    let state = with_ai(&RevisionClassification::new(revision(1)), &five);
    // Admin may add a sixth child beyond the AI bound (Q17).
    let added = admin(&state, KY_NIEM, OverrideKind::Add);
    assert_eq!(children(&added).len(), 6);
    // An exclusion holds through every rerun of the same revision (Q18).
    let excluded = admin(&added, TINH_ME, OverrideKind::Exclude);
    let rerun = with_ai(&excluded.rerun().unwrap(), &[TINH_ME, TINH_CHA]);
    assert_eq!(children(&rerun), sorted(&[TINH_CHA, KY_NIEM]));
    // `clear` returns the group to the latest valid AI result.
    let cleared = admin(&rerun, TINH_ME, OverrideKind::Clear);
    assert_eq!(children(&cleared), sorted(&[TINH_ME, TINH_CHA, KY_NIEM]));
    assert_eq!(cleared.override_version().get(), 4);
    // Version, authority and identity rules.
    let stale = OverrideCommand {
        expected: added.override_version(),
        ..command(&cleared, ANH_EM, OverrideKind::Exclude)
    };
    assert_eq!(
        decide_override(true, &cleared, &stale, &tree),
        OverrideOutcome::Conflict {
            current: cleared.override_version()
        }
    );
    let refused = |n, kind| {
        let OverrideOutcome::Refused(r) =
            decide_override(true, &cleared, &command(&cleared, n, kind), &tree)
        else {
            panic!("accepted {n}");
        };
        r
    };
    assert_eq!(
        decide_override(
            false,
            &cleared,
            &command(&cleared, ANH_EM, OverrideKind::Add),
            &tree
        ),
        OverrideOutcome::Refused(OverrideRefusal::NotAuthorized)
    );
    assert_eq!(
        refused(GIA_DINH, OverrideKind::Add),
        OverrideRefusal::NotChild(id(GIA_DINH))
    );
    assert_eq!(
        refused(THO, OverrideKind::Exclude),
        OverrideRefusal::NotChild(id(THO))
    );
    assert_eq!(
        refused(99, OverrideKind::Clear),
        OverrideRefusal::UnknownTag(id(99))
    );
    assert_eq!(
        refused(DONG_HO, OverrideKind::Add),
        OverrideRefusal::Retired(id(DONG_HO))
    );
    let foreign = OverrideCommand {
        revision: revision(2),
        ..command(&cleared, ANH_EM, OverrideKind::Add)
    };
    assert_eq!(
        decide_override(true, &cleared, &foreign, &tree),
        OverrideOutcome::Refused(OverrideRefusal::InvalidFacts)
    );
    // Excluding a retired child is lawful (and moot); a same-state command still advances.
    let moot = admin(&cleared, DONG_HO, OverrideKind::Exclude);
    let OverrideOutcome::Accepted(again) = decide_override(
        true,
        &moot,
        &command(&moot, DONG_HO, OverrideKind::Exclude),
        &tree,
    ) else {
        panic!("same-state command refused");
    };
    assert!(!again.changed());
    assert_eq!(again.version().get(), moot.override_version().get() + 1);
}

#[test]
fn a_merge_collision_resolves_with_the_exclusion_winning() {
    // Before the merge: Admin added Tình cha and excluded Tình mẹ; AI picked Tình cha.
    let before = catalog();
    let state = with_ai(&RevisionClassification::new(revision(1)), &[TINH_CHA]);
    let state = admin_on(&before, &state, TINH_CHA, OverrideKind::Add);
    let state = admin_on(&before, &state, TINH_ME, OverrideKind::Exclude);
    assert_eq!(children(&state), ids(&[TINH_CHA]));
    // The operator merges Tình cha into Tình mẹ: add and exclude now name one identity.
    let merged = decide_tree_change(
        &before,
        &TreeChange::Merge {
            source: id(TINH_CHA),
            target: id(TINH_ME),
        },
    )
    .unwrap();
    let view = classify(&WorkTags::EMPTY, &state, &merged, AiVisibility::Shown).unwrap();
    assert!(
        view.children().is_empty(),
        "exclusion must win the collision"
    );
    assert!(!view.matches(id(GIA_DINH)));
    // The other direction: the exclusion was stored on the identity that later merges away.
    // Comparing stored identities instead of canonical ones would let Tình mẹ through.
    let reverse = RevisionClassification::new(revision(1));
    let reverse = admin_on(&before, &reverse, TINH_ME, OverrideKind::Add);
    let reverse = admin_on(&before, &reverse, TINH_CHA, OverrideKind::Exclude);
    assert_eq!(children(&reverse), ids(&[TINH_ME]));
    let view = classify(&WorkTags::EMPTY, &reverse, &merged, AiVisibility::Shown).unwrap();
    assert!(
        view.children().is_empty(),
        "an exclusion on a merged-away identity still wins"
    );
    // A new command decides the whole canonical group: both stored rows are replaced.
    let OverrideOutcome::Accepted(write) = decide_override(
        true,
        &state,
        &command(&state, TINH_CHA, OverrideKind::Add),
        &merged,
    ) else {
        panic!("group command refused");
    };
    assert_eq!(write.group(), id(TINH_ME));
    assert_eq!(
        write.overrides(),
        [Override {
            tag: id(TINH_ME),
            action: OverrideAction::Add
        }]
    );
    let state = admin_on(&merged, &state, TINH_ME, OverrideKind::Add);
    let view = classify(&WorkTags::EMPTY, &state, &merged, AiVisibility::Shown).unwrap();
    assert_eq!(view.children(), ids(&[TINH_ME]).as_slice());
    // `clear` on any member clears the whole group, back to the (canonical) AI result.
    let state = admin_on(&merged, &state, TINH_CHA, OverrideKind::Clear);
    assert!(state.overrides().is_empty());
    let view = classify(&WorkTags::EMPTY, &state, &merged, AiVisibility::Shown).unwrap();
    assert_eq!(view.children(), ids(&[TINH_ME]).as_slice());
}

#[test]
fn a_new_revision_starts_empty_even_with_the_same_content_hash() {
    let content = || {
        TitledDocument::author(
            Document::new(DocumentFormat::Default, "Mẹ ơi #nhớ").unwrap(),
            Some("Mẹ"),
        )
        .unwrap()
    };
    // R1 and R2 carry byte-identical content, so the same content hash.
    let (r1, r2) = (revision(1), revision(2));
    assert_eq!(ContentHash::of(&content()), ContentHash::of(&content()));
    let r1_state = with_ai(&RevisionClassification::new(r1), &[TINH_ME]);
    let r1_state = admin(&r1_state, KY_NIEM, OverrideKind::Add);
    let r2_state = RevisionClassification::new(r2);
    assert!(r2_state.ai().is_empty() && r2_state.overrides().is_empty());
    // R1's job result and R1's Admin command cannot land on R2.
    let r1_result = AiResult {
        revision: r1,
        generation: r2_state.allowed(),
        response: AiResponse::Labels(ids(&[TINH_ME])),
    };
    assert_eq!(
        decide_ai_result(&r2_state, &r1_result, &catalog()),
        AiOutcome::InvalidFacts
    );
    // While R2 waits or is rejected, the public R1 keeps R1's classification.
    let tags = author(None, &[KY_UC]);
    assert_eq!(
        project(&tags, &r1_state).children(),
        sorted(&[TINH_ME, KY_NIEM]).as_slice()
    );
    assert!(project(&tags, &r2_state).children().is_empty());
}

#[test]
fn classification_never_moves_the_author_metadata_or_the_content_identity() {
    // Default and Markdown sources with `#`, as authors write them (Q01, Q13).
    let contents = [
        TitledDocument::author(
            Document::new(DocumentFormat::Default, "#thơ #mẹ\nKhổ hai #2").unwrap(),
            Some("Mẹ"),
        )
        .unwrap(),
        TitledDocument::author(
            Document::new(DocumentFormat::Markdown, "# Mẹ\n\nĐoạn #thơ.\n\n## Khổ #2").unwrap(),
            None,
        )
        .unwrap(),
    ];
    let tags = author(Some(THO), &[KY_UC, GIA_DINH]);
    let rev = revision(1);
    let hashes: Vec<ContentHash> = contents.iter().map(ContentHash::of).collect();
    let issues: Vec<_> = contents.iter().map(submission_issues).collect();
    let digest = MetadataDigest::of(&tags);
    // Every classification change this slice defines, including catalog ones.
    let mut state = RevisionClassification::new(rev);
    state = with_ai(&state, &[TINH_ME, ME_HIEN]);
    state = admin(&state, KY_NIEM, OverrideKind::Add);
    state = admin(&state, TINH_ME, OverrideKind::Exclude);
    state = with_ai(&state.rerun().unwrap(), &[ANH_EM]);
    state = admin(&state, TINH_ME, OverrideKind::Clear);
    let merged = decide_tree_change(
        &catalog(),
        &TreeChange::Merge {
            source: id(ANH_EM),
            target: id(TINH_ME),
        },
    )
    .unwrap();
    let view = classify(&tags, &state, &merged, AiVisibility::Shown).unwrap();
    assert_eq!(view.children(), sorted(&[TINH_ME, KY_NIEM]).as_slice());
    // Untouched: revision identity, every TagId (the merged one stays in the tree), the author
    // tags and their digest, content hashes and the submission verdict. No function of this
    // slice takes a `MetadataVersion`, a content hash or a publication pointer at all.
    assert_eq!(state.revision(), rev);
    assert_eq!(merged.len(), catalog().len());
    assert_eq!(merged.node(id(ANH_EM)).map(|n| n.id), Some(id(ANH_EM)));
    assert_eq!(tags, author(Some(THO), &[KY_UC, GIA_DINH]));
    assert_eq!(MetadataDigest::of(&tags), digest);
    let after: Vec<ContentHash> = contents.iter().map(ContentHash::of).collect();
    assert_eq!(after, hashes);
    assert_eq!(
        contents.iter().map(submission_issues).collect::<Vec<_>>(),
        issues
    );
    assert!(issues.iter().all(|i| i.is_empty()));
}

#[test]
fn withholding_ai_keeps_the_author_part_and_admin_overrides() {
    let tags = author(None, &[KY_UC]);
    let state = with_ai(&RevisionClassification::new(revision(1)), &[TINH_ME]);
    let state = admin(&state, TINH_CHA, OverrideKind::Add);
    let view = classify(&tags, &state, &catalog(), AiVisibility::Withheld).unwrap();
    assert_eq!(view.roots(), ids(&[KY_UC]).as_slice());
    assert_eq!(view.children(), ids(&[TINH_CHA]).as_slice());
    assert_eq!(view.parents(), ids(&[GIA_DINH]).as_slice());
}

#[test]
fn retiring_or_merging_an_attached_child_hides_or_redirects_it_without_rewriting() {
    let tags = author(None, &[KY_UC]);
    let state = with_ai(
        &RevisionClassification::new(revision(1)),
        &[TINH_ME, TINH_CHA],
    );
    let retired = decide_tree_change(
        &catalog(),
        &TreeChange::Retire {
            id: id(TINH_CHA),
            successor: Some(id(ANH_EM)),
        },
    )
    .unwrap();
    // Retired: hidden publicly, not moved to its successor; the stored AI set is untouched.
    let view = classify(&tags, &state, &retired, AiVisibility::Shown).unwrap();
    assert_eq!(view.children(), ids(&[TINH_ME]).as_slice());
    assert_eq!(state.ai(), ids(&[TINH_ME, TINH_CHA]).as_slice());
    // Merged: the stored identity now resolves to its target, and counts once.
    let merged = decide_tree_change(
        &catalog(),
        &TreeChange::Merge {
            source: id(TINH_CHA),
            target: id(TINH_ME),
        },
    )
    .unwrap();
    let view = classify(&tags, &state, &merged, AiVisibility::Shown).unwrap();
    assert_eq!(view.children(), ids(&[TINH_ME]).as_slice());
    // An author root retired later disappears from the public roots; a merged one redirects.
    let tags = author(None, &[MUA, KY_UC]);
    let mua_retired = decide_tree_change(
        &catalog(),
        &TreeChange::Retire {
            id: id(MUA),
            successor: None,
        },
    )
    .unwrap();
    let view = classify(&tags, &state, &mua_retired, AiVisibility::Shown).unwrap();
    assert_eq!(view.roots(), ids(&[KY_UC]).as_slice());
    let mua_merged = decide_tree_change(
        &catalog(),
        &TreeChange::Merge {
            source: id(MUA),
            target: id(KY_UC),
        },
    )
    .unwrap();
    let view = classify(&tags, &state, &mua_merged, AiVisibility::Shown).unwrap();
    assert_eq!(view.roots(), ids(&[KY_UC]).as_slice());
}

/// The truth table AC-04 names. Each row: author roots, AI labels, Admin commands (in order),
/// then the expected effective children and whether a Gia đình filter matches.
#[test]
fn truth_table_for_sources_canonicalisation_and_revisions() {
    use OverrideKind::{Add, Clear, Exclude};
    type Row = (
        &'static str,
        &'static [u128],
        &'static [u128],
        &'static [(u128, OverrideKind)],
        &'static [u128],
        bool,
    );
    let rows: &[Row] = &[
        ("0 children", &[KY_UC], &[], &[], &[], false),
        ("1 child", &[KY_UC], &[TINH_ME], &[], &[TINH_ME], true),
        (
            "5 children",
            &[],
            &[TINH_ME, TINH_CHA, ANH_EM, ONG_BA, CON_CHAU],
            &[],
            &[TINH_ME, TINH_CHA, ANH_EM, ONG_BA, CON_CHAU],
            true,
        ),
        (
            "merged identity counts as its target",
            &[],
            &[ME_HIEN, TINH_ME],
            &[],
            &[TINH_ME],
            true,
        ),
        (
            "same search key, two identities",
            &[],
            &[MA, MA_ACUTE],
            &[],
            &[MA, MA_ACUTE],
            true,
        ),
        (
            "parent outside the author's roots",
            &[KY_UC],
            &[TINH_ME],
            &[],
            &[TINH_ME],
            true,
        ),
        (
            "child of the author's own root",
            &[KY_UC],
            &[KY_NIEM],
            &[],
            &[KY_NIEM],
            false,
        ),
        (
            "Admin add beyond AI",
            &[],
            &[TINH_ME],
            &[(KY_NIEM, Add)],
            &[TINH_ME, KY_NIEM],
            true,
        ),
        (
            "Admin exclude",
            &[],
            &[TINH_ME, TINH_CHA],
            &[(TINH_ME, Exclude)],
            &[TINH_CHA],
            true,
        ),
        (
            "exclude through a merged name",
            &[],
            &[TINH_ME],
            &[(ME_HIEN, Exclude)],
            &[],
            false,
        ),
        (
            "clear after exclude",
            &[],
            &[TINH_ME],
            &[(TINH_ME, Exclude), (TINH_ME, Clear)],
            &[TINH_ME],
            true,
        ),
        (
            "add then exclude same group",
            &[],
            &[],
            &[(TINH_ME, Add), (ME_HIEN, Exclude)],
            &[],
            false,
        ),
        (
            "exclude of a retired child is moot",
            &[],
            &[TINH_ME],
            &[(DONG_HO, Exclude)],
            &[TINH_ME],
            true,
        ),
    ];
    for (name, roots, labels, commands, expected, gia_dinh) in rows {
        let mut state = with_ai(&RevisionClassification::new(revision(1)), labels);
        for (n, kind) in *commands {
            state = admin(&state, *n, *kind);
        }
        let view = project(&author(None, roots), &state);
        assert_eq!(view.children(), sorted(expected).as_slice(), "{name}");
        assert_eq!(view.matches(id(GIA_DINH)), *gia_dinh, "{name}");
        assert_eq!(
            view.roots(),
            ids(roots).as_slice(),
            "{name}: author roots untouched"
        );
    }
}

#[test]
fn names_reach_one_identity_through_alias_and_nfc_nfd_but_never_through_a_search_key() {
    let label = |raw| TagLabel::parse(raw).unwrap();
    let me = CatalogTag::restore(
        id(TINH_ME),
        TagFacet::Theme,
        label("Tình mẹ"),
        label("Tình mẹ").slug(),
        None,
        TagStatus::Active,
    )
    .unwrap()
    .under(id(GIA_DINH))
    .unwrap();
    // NFD spelling, upper case: the same slug.
    let nfd = TagSlug::parse("TI\u{0300}NH-ME\u{0323}").unwrap();
    assert_eq!(&nfd, me.slug());
    // An alias resolves directly to its canonical child.
    let alias = TagAlias::restore(label("Mẹ hiền"), label("Mẹ hiền").slug(), id(TINH_ME)).unwrap();
    let holder = SlugHolder {
        tag: alias.target(),
        kind: SlugKind::Alias,
    };
    let via_alias = match resolve_slug(alias.slug(), Some(holder), Some(&me)).unwrap() {
        SlugResolution::Redirect(tag) => tag.id(),
        other => panic!("{other:?}"),
    };
    // Admin commands through the alias, the NFD name and the merged identity decide one group.
    let state = with_ai(&RevisionClassification::new(revision(1)), &[TINH_ME]);
    for (via, n) in [
        ("alias", via_alias),
        ("merged", id(ME_HIEN)),
        ("direct", id(TINH_ME)),
    ] {
        let cmd = OverrideCommand {
            tag: n,
            ..command(&state, 0, OverrideKind::Exclude)
        };
        let OverrideOutcome::Accepted(write) = decide_override(true, &state, &cmd, &catalog())
        else {
            panic!("{via}");
        };
        assert_eq!(write.group(), id(TINH_ME), "{via}");
    }
    // `ma` and `má` share a search key but stay two children with two groups.
    assert_eq!(label("ma").search_key(), label("má").search_key());
    assert_ne!(label("ma").slug(), label("má").slug());
    let excluded = admin(
        &with_ai(&state.rerun().unwrap(), &[MA, MA_ACUTE]),
        MA,
        OverrideKind::Exclude,
    );
    assert_eq!(children(&excluded), ids(&[MA_ACUTE]));
}

/// Bounded-exhaustive: every AI subset of six raw identities (64) × every override assignment
/// (none/add/exclude) over the same six (729) on a fixed tree. The oracle restates the rule with
/// sets; it shares no loop with `classify`.
#[test]
fn projection_matches_the_set_rule_exhaustively() {
    let tree = catalog();
    let pool = [TINH_ME, ME_HIEN, TINH_CHA, DONG_HO, KY_NIEM, MA];
    let active_child = |t: TagId| match tree.resolve(t) {
        Resolution::Active(c) if tree.node(c).unwrap().is_child() => Some(c),
        _ => None,
    };
    let tags = author(None, &[KY_UC]);
    for mask in 0u32..64 {
        let labels: Vec<TagId> = (0..6)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| id(pool[i]))
            .collect();
        let base = RevisionClassification::restore(
            revision(1),
            EnrichmentGeneration::FIRST,
            labels.clone(),
            Some(EnrichmentGeneration::FIRST),
            Vec::new(),
            OverrideVersion::FIRST,
        );
        // Six labels exceed the AI bound; storage never holds them. Merged or retired members
        // are lawful: the catalog may change after the AI wrote them.
        let Some(base) = base else { continue };
        for code in 0u32..729 {
            let mut overrides = Vec::new();
            let mut c = code;
            for n in pool {
                match c % 3 {
                    1 => overrides.push(Override {
                        tag: id(n),
                        action: OverrideAction::Add,
                    }),
                    2 => overrides.push(Override {
                        tag: id(n),
                        action: OverrideAction::Exclude,
                    }),
                    _ => {}
                }
                c /= 3;
            }
            let state = RevisionClassification::restore(
                base.revision(),
                base.allowed(),
                base.ai().to_vec(),
                base.ai_generation(),
                overrides.clone(),
                OverrideVersion::FIRST,
            )
            .unwrap();
            let view = classify(&tags, &state, &tree, AiVisibility::Shown).unwrap();
            let adds = overrides.iter().filter(|o| o.action == OverrideAction::Add);
            let candidates: BTreeSet<TagId> = labels
                .iter()
                .copied()
                .chain(adds.map(|o| o.tag))
                .filter_map(active_child)
                .collect();
            let excluded: BTreeSet<TagId> = overrides
                .iter()
                .filter(|o| o.action == OverrideAction::Exclude)
                .filter_map(|o| tree.resolve(o.tag).id())
                .collect();
            let expected: Vec<TagId> = candidates.difference(&excluded).copied().collect();
            assert_eq!(
                view.children(),
                expected.as_slice(),
                "mask {mask} code {code}"
            );
            let parents: BTreeSet<TagId> = expected
                .iter()
                .map(|c| tree.node(*c).unwrap().parent.unwrap())
                .collect();
            assert_eq!(
                view.parents(),
                parents.into_iter().collect::<Vec<_>>().as_slice()
            );
            // Q12: a root filter ⇔ the author's root or a parent of an effective child.
            let under_gia_dinh = expected
                .iter()
                .any(|c| tree.node(*c).unwrap().parent == Some(id(GIA_DINH)));
            assert_eq!(view.matches(id(GIA_DINH)), under_gia_dinh);
            assert!(view.matches(id(KY_UC)));
        }
    }
}

/// Storage returns overrides in its own order (#736 keys rows by identity). A command that
/// leaves the same overrides is a same-state command whatever that order is (found on real
/// PostgreSQL: an order-sensitive comparison reported `changed` for a repeated exclusion).
#[test]
fn a_repeated_command_is_unchanged_whatever_order_storage_returns() {
    let state = admin(
        &admin(
            &RevisionClassification::new(revision(1)),
            TINH_ME,
            OverrideKind::Exclude,
        ),
        TINH_CHA,
        OverrideKind::Add,
    );
    // The same overrides, reversed, as an adapter ordering rows by identity might return them.
    let mut reversed = state.overrides().to_vec();
    reversed.reverse();
    assert_ne!(reversed, state.overrides());
    let stored = RevisionClassification::restore(
        state.revision(),
        state.allowed(),
        Vec::new(),
        None,
        reversed,
        state.override_version(),
    )
    .unwrap();
    for (n, kind) in [
        (TINH_ME, OverrideKind::Exclude),
        (TINH_CHA, OverrideKind::Add),
    ] {
        let OverrideOutcome::Accepted(write) =
            decide_override(true, &stored, &command(&stored, n, kind), &catalog())
        else {
            panic!("refused");
        };
        assert!(!write.changed(), "{n}: same overrides in another order");
        assert_eq!(write.version().get(), stored.override_version().get() + 1);
    }
    let OverrideOutcome::Accepted(write) = decide_override(
        true,
        &stored,
        &command(&stored, TINH_ME, OverrideKind::Add),
        &catalog(),
    ) else {
        panic!("refused");
    };
    assert!(write.changed());
}

// #737: what a public read projects from the sources it loads.

fn catalog_row(n: u128, label: &str, parent: Option<u128>, status: TagStatus) -> CatalogTag {
    let label = TagLabel::parse(label).unwrap();
    let facet = if n == THO {
        TagFacet::Form
    } else {
        TagFacet::Theme
    };
    let tag = CatalogTag::restore(id(n), facet, label.clone(), label.slug(), None, status).unwrap();
    match parent {
        None => tag,
        Some(parent) => tag.under(id(parent)).unwrap(),
    }
}

/// The illustrative catalog as rows: labels decide the catalog order of chips.
fn catalog_rows() -> Vec<CatalogTag> {
    let gd = Some(GIA_DINH);
    vec![
        catalog_row(THO, "Thơ", None, TagStatus::Active),
        catalog_row(KY_UC, "Ký ức", None, TagStatus::Active),
        catalog_row(KY_NIEM, "Kỷ niệm", Some(KY_UC), TagStatus::Active),
        catalog_row(GIA_DINH, "Gia đình", None, TagStatus::Active),
        catalog_row(TINH_ME, "Tình mẹ", gd, TagStatus::Active),
        catalog_row(TINH_CHA, "Tình cha", gd, TagStatus::Active),
        catalog_row(ANH_EM, "Anh em", gd, TagStatus::Active),
        catalog_row(ONG_BA, "Ông bà", gd, TagStatus::Active),
        catalog_row(CON_CHAU, "Con cháu", gd, TagStatus::Active),
        catalog_row(MA, "Ma", gd, TagStatus::Active),
        catalog_row(MA_ACUTE, "Má", gd, TagStatus::Active),
        catalog_row(
            ME_HIEN,
            "Mẹ hiền",
            gd,
            TagStatus::Merged { into: id(TINH_ME) },
        ),
        catalog_row(
            DONG_HO,
            "Đồng hồ",
            gd,
            TagStatus::Retired {
                successor: Some(id(MUA)),
            },
        ),
        catalog_row(MUA, "Mùa", None, TagStatus::Active),
    ]
}

#[test]
fn a_read_projects_the_same_classification_from_its_sources() {
    // The tree a read builds from its rows resolves like the stored tree (successor hints are
    // dropped: resolution never follows them).
    let tree = resolution_tree(&catalog_rows()).unwrap();
    for n in [KY_UC, TINH_ME, ME_HIEN, DONG_HO, MUA] {
        assert_eq!(tree.resolve(id(n)), catalog().resolve(id(n)), "{n}");
    }
    let state = admin(
        &admin(
            &with_ai(&RevisionClassification::new(revision(1)), &[ANH_EM]),
            ME_HIEN,
            OverrideKind::Add,
        ),
        ONG_BA,
        OverrideKind::Exclude,
    );
    let tags = author(Some(THO), &[KY_UC]);
    assert_eq!(
        classify_sources(&tags, state.ai(), state.overrides(), &tree).unwrap(),
        classify(&tags, &state, &catalog(), AiVisibility::Shown).unwrap()
    );
    assert_eq!(
        classify_sources(&tags, &[], state.overrides(), &tree).unwrap(),
        classify(&tags, &state, &catalog(), AiVisibility::Withheld).unwrap()
    );
    // A child whose parent row is missing is not a tree.
    let orphan: Vec<CatalogTag> = catalog_rows()
        .into_iter()
        .filter(|t| t.id() != id(GIA_DINH))
        .collect();
    assert_eq!(resolution_tree(&orphan), Err(CatalogIntegrity));
}

#[test]
fn chips_are_at_most_three_effective_children_in_catalog_order() {
    let rows = catalog_rows();
    let tree = resolution_tree(&rows).unwrap();
    let mut state = RevisionClassification::new(revision(1));
    // Six Admin children (Q17), one through a merged identity, one retired.
    for n in [TINH_CHA, ONG_BA, MA_ACUTE, CON_CHAU, ME_HIEN, ANH_EM] {
        state = admin(&state, n, OverrideKind::Add);
    }
    let shown = |state: &RevisionClassification| -> Vec<String> {
        let classification =
            classify_sources(&author(None, &[KY_UC]), &[], state.overrides(), &tree).unwrap();
        child_chips(&classification, &rows)
            .unwrap()
            .iter()
            .map(|t| t.slug().as_str().to_owned())
            .collect()
    };
    // Folded keys: anh em, con chau, ma (Má), ong ba, tinh cha, tinh me.
    assert_eq!(shown(&state), ["anh-em", "con-cháu", "má"]);
    assert_eq!(MAX_CHILD_CHIPS, 3);
    // Every effective child still selects the work, chip or not.
    let classification =
        classify_sources(&author(None, &[KY_UC]), &[], state.overrides(), &tree).unwrap();
    for n in [
        TINH_CHA, ONG_BA, MA_ACUTE, CON_CHAU, TINH_ME, ANH_EM, GIA_DINH,
    ] {
        assert!(classification.matches(id(n)), "{n}");
    }
    // Excluding two moves the next ones in; a classification without children has no chips.
    state = admin(&state, ANH_EM, OverrideKind::Exclude);
    state = admin(&state, MA_ACUTE, OverrideKind::Exclude);
    assert_eq!(shown(&state), ["con-cháu", "ông-bà", "tình-cha"]);
    assert!(shown(&RevisionClassification::new(revision(2))).is_empty());
    // A child row missing from the read is corruption.
    let classification = classify_sources(
        &author(None, &[]),
        &[],
        &[Override {
            tag: id(ANH_EM),
            action: OverrideAction::Add,
        }],
        &tree,
    )
    .unwrap();
    let without: Vec<CatalogTag> = rows.into_iter().filter(|t| t.id() != id(ANH_EM)).collect();
    assert_eq!(
        child_chips(&classification, &without),
        Err(CatalogIntegrity)
    );
}
