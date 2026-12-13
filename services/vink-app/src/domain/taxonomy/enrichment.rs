//! Per-revision classification sources (Epic #734 PR 01; Q06–Q13, Q17–Q19, Q24) and the
//! projection discovery reads.
//!
//! On top of the author's snapshot (one form, up to three roots), AI and Admin attach CHILD
//! themes to one exact revision:
//!
//! - one successful AI run replaces the revision's whole AI set with 0..=5 distinct allowed
//!   children; a failure, an invalid response or a stale generation changes nothing;
//! - Admin adds, excludes or clears one child per command, under its own version; an exclusion
//!   holds through every rerun of the revision, `clear` returns the group to the AI result;
//! - identities are canonicalised through merges before anything is counted or compared, and a
//!   new command decides the whole canonical group; when a merge makes an add and an exclusion
//!   collide, the exclusion wins.
//!
//! effective children = canonical(AI ∪ Admin add) − canonical(Admin exclude), active children only.
//! Their active parents serve discovery only; they take no author slot. Nothing here writes
//! [`super::WorkTags`], [`super::MetadataDigest`], a content hash or a publication pointer, and
//! a revision with another `RevisionId` starts empty even when its content hash is the same.

use std::collections::BTreeSet;

use super::assignment::WorkTags;
use super::catalog::{CatalogIntegrity, CatalogTag, TagStatus};
use super::listing::catalog_order;
use super::tree::{CatalogTree, Resolution, TagLevel, TreeNode};
use crate::domain::ids::{RevisionId, TagId};

/// Most distinct children one AI run may attach to a revision (Q06). Admin is not bound by it
/// (Q17): each Admin command edits one identity, and lists stay bounded at the API.
pub const MAX_AI_CHILDREN: usize = 5;
/// Most raw identities one AI response may carry before canonicalisation: every allowed child
/// twice (directly and through a merged identity) is still an answer; more is malformed.
pub const MAX_AI_REFS: usize = 2 * MAX_AI_CHILDREN;

positive_token!(
    /// The AI job generation a revision currently accepts (Q10). A result writes only with this
    /// generation, at most once; a rerun opens the next one and keeps the current AI set until a
    /// new valid result replaces it.
    EnrichmentGeneration
);

positive_token!(
    /// Optimistic-concurrency version of a revision's Admin overrides (Q09/Q10), independent of
    /// the AI generation: a rerun never moves it, and every accepted command advances it.
    OverrideVersion
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideAction {
    Add,
    Exclude,
}

/// One effective Admin override on a revision. Stored identities stay as written; a merge can
/// later put two of them in one canonical group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Override {
    pub tag: TagId,
    pub action: OverrideAction,
}

/// AI and Admin classification of exactly one revision.
/// ```compile_fail
/// use vink_app_core::domain::taxonomy::RevisionClassification;
/// let state = RevisionClassification { ai: Vec::new() };
/// ```
/// Lawful twin: a revision's classification starts empty.
/// ```
/// use vink_app_core::domain::ids::RevisionId;
/// use vink_app_core::domain::taxonomy::RevisionClassification;
/// let revision = RevisionId::parse("44444444-4444-4444-8444-444444444444").unwrap();
/// let state = RevisionClassification::new(revision);
/// assert!(state.ai().is_empty() && state.overrides().is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionClassification {
    revision: RevisionId,
    allowed: EnrichmentGeneration,
    ai: Vec<TagId>,
    ai_generation: Option<EnrichmentGeneration>,
    overrides: Vec<Override>,
    override_version: OverrideVersion,
}

impl RevisionClassification {
    /// No AI result, no override: where every revision starts (Q19), whatever its content hash.
    pub const fn new(revision: RevisionId) -> Self {
        Self {
            revision,
            allowed: EnrichmentGeneration::FIRST,
            ai: Vec::new(),
            ai_generation: None,
            overrides: Vec::new(),
            override_version: OverrideVersion::FIRST,
        }
    }

    /// Storage reconstruction: structure only. The AI set is distinct and within the AI bound,
    /// was written by an opened generation, and no identity carries two overrides.
    pub fn restore(
        revision: RevisionId,
        allowed: EnrichmentGeneration,
        ai: Vec<TagId>,
        ai_generation: Option<EnrichmentGeneration>,
        overrides: Vec<Override>,
        override_version: OverrideVersion,
    ) -> Option<Self> {
        let distinct_ai = ai.iter().enumerate().all(|(i, id)| !ai[..i].contains(id));
        let distinct_overrides = overrides
            .iter()
            .enumerate()
            .all(|(i, o)| overrides[..i].iter().all(|p| p.tag != o.tag));
        let generation_opened = match ai_generation {
            None => ai.is_empty(),
            Some(written) => written <= allowed,
        };
        (ai.len() <= MAX_AI_CHILDREN && distinct_ai && distinct_overrides && generation_opened)
            .then_some(Self {
                revision,
                allowed,
                ai,
                ai_generation,
                overrides,
                override_version,
            })
    }

    pub const fn revision(&self) -> RevisionId {
        self.revision
    }

    pub const fn allowed(&self) -> EnrichmentGeneration {
        self.allowed
    }

    /// The last valid AI result, canonical when written.
    pub fn ai(&self) -> &[TagId] {
        &self.ai
    }

    pub const fn ai_generation(&self) -> Option<EnrichmentGeneration> {
        self.ai_generation
    }

    pub fn overrides(&self) -> &[Override] {
        &self.overrides
    }

    pub const fn override_version(&self) -> OverrideVersion {
        self.override_version
    }

    /// Opens the next generation for an operator-requested rerun (Q10/Q14). Results of older
    /// generations become stale; the current AI set and every override stay. `None` when the
    /// generation is exhausted.
    pub fn rerun(&self) -> Option<Self> {
        Some(Self {
            allowed: self.allowed.next()?,
            ..self.clone()
        })
    }
}

/// What a provider call produced. Only `Labels` can change the AI set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiResponse {
    /// The child identities the model picked from the catalog it was given (Q08). Empty is a
    /// valid answer and clears the AI set.
    Labels(Vec<TagId>),
    Timeout,
    ProviderError,
    /// Unparseable or off-contract output.
    Malformed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiResult {
    pub revision: RevisionId,
    pub generation: EnrichmentGeneration,
    pub response: AiResponse,
}

/// Why a result left the AI set as it was (Q11). None of these touches moderation, publication
/// or the publication time; that isolation is the worker's (#739).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiFailure {
    Timeout,
    Provider,
    Malformed,
    TooManyRefs,
    TooManyChildren,
    /// Not an active child in the catalog at commit time (unknown, form, root or retired).
    NotAllowed(TagId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiWrite {
    generation: EnrichmentGeneration,
    children: Vec<TagId>,
    changed: bool,
}

impl AiWrite {
    pub const fn generation(&self) -> EnrichmentGeneration {
        self.generation
    }

    /// The new AI set, canonical and distinct, in the response's first-seen order.
    pub fn children(&self) -> &[TagId] {
        &self.children
    }

    pub const fn changed(&self) -> bool {
        self.changed
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiOutcome {
    /// Replace the revision's AI set (overrides untouched).
    Replaced(AiWrite),
    /// Not the open generation, or that generation already wrote: nothing written.
    Stale { allowed: EnrichmentGeneration },
    /// Nothing written; the previous valid AI set stays.
    Kept(AiFailure),
    /// The result belongs to another revision. Fail closed.
    InvalidFacts,
}

/// The one AI-set transition. Precedence: other revision → generation fence → provider failure
/// → raw bound → each identity must resolve to an active child → distinct bound.
pub fn decide_ai_result(
    state: &RevisionClassification,
    result: &AiResult,
    tree: &CatalogTree,
) -> AiOutcome {
    use AiOutcome::{InvalidFacts, Kept, Replaced, Stale};
    if result.revision != state.revision {
        return InvalidFacts;
    }
    if result.generation != state.allowed || state.ai_generation == Some(state.allowed) {
        return Stale {
            allowed: state.allowed,
        };
    }
    let raw = match &result.response {
        AiResponse::Labels(ids) => ids,
        AiResponse::Timeout => return Kept(AiFailure::Timeout),
        AiResponse::ProviderError => return Kept(AiFailure::Provider),
        AiResponse::Malformed => return Kept(AiFailure::Malformed),
    };
    if raw.len() > MAX_AI_REFS {
        return Kept(AiFailure::TooManyRefs);
    }
    let mut children = Vec::with_capacity(raw.len());
    for id in raw {
        let Some(child) = active_child(tree, *id) else {
            return Kept(AiFailure::NotAllowed(*id));
        };
        if !children.contains(&child) {
            children.push(child);
        }
    }
    if children.len() > MAX_AI_CHILDREN {
        return Kept(AiFailure::TooManyChildren);
    }
    let changed = children != state.ai;
    Replaced(AiWrite {
        generation: state.allowed,
        children,
        changed,
    })
}

fn active_child(tree: &CatalogTree, id: TagId) -> Option<TagId> {
    match tree.resolve(id) {
        Resolution::Active(canonical) => {
            tree.node(canonical).filter(|n| n.is_child()).map(|n| n.id)
        }
        Resolution::Retired(_) | Resolution::Unknown => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideKind {
    Add,
    Exclude,
    /// Withdraw every override of the canonical group; the AI result applies again.
    Clear,
}

/// One Admin command on one identity of one revision (Q09/Q17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverrideCommand {
    pub revision: RevisionId,
    pub expected: OverrideVersion,
    pub tag: TagId,
    pub kind: OverrideKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideRefusal {
    /// No current classification authority. Moderation or comment grants do not confer it (Q04).
    NotAuthorized,
    UnknownTag(TagId),
    /// A form or a root: overrides attach children only; author roots are not edited here.
    NotChild(TagId),
    /// A retired child cannot be newly attached (Q22); excluding or clearing it is allowed.
    Retired(TagId),
    /// The facts do not belong to the command. Fail closed; not an operator-facing error.
    InvalidFacts,
    VersionExhausted,
}

/// An accepted command: the next version and the revision's whole override list. The adapter
/// keeps the replaced rows as audit (who, authority, action, version) instead of deleting them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverrideWrite {
    version: OverrideVersion,
    group: TagId,
    overrides: Vec<Override>,
    changed: bool,
}

impl OverrideWrite {
    pub const fn version(&self) -> OverrideVersion {
        self.version
    }

    /// The canonical identity whose group this command decided.
    pub const fn group(&self) -> TagId {
        self.group
    }

    pub fn overrides(&self) -> &[Override] {
        &self.overrides
    }

    /// `false` when the list is unchanged; the version still advances.
    pub const fn changed(&self) -> bool {
        self.changed
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverrideOutcome {
    Accepted(OverrideWrite),
    /// Nothing written; re-read the revision's overrides instead of resubmitting blindly.
    Conflict {
        current: OverrideVersion,
    },
    Refused(OverrideRefusal),
}

/// The one override transition. Precedence: authority → revision → version → exhausted version
/// → the identity (known, a child, not newly attaching a retired one) → stored overrides must
/// resolve in this tree. A new command replaces every override of its canonical group.
pub fn decide_override(
    can_classify: bool,
    state: &RevisionClassification,
    command: &OverrideCommand,
    tree: &CatalogTree,
) -> OverrideOutcome {
    use OverrideOutcome::{Accepted, Conflict, Refused};
    use OverrideRefusal::*;
    if !can_classify {
        return Refused(NotAuthorized);
    }
    if command.revision != state.revision {
        return Refused(InvalidFacts);
    }
    if command.expected != state.override_version {
        return Conflict {
            current: state.override_version,
        };
    }
    let Some(version) = state.override_version.next() else {
        return Refused(VersionExhausted);
    };
    let resolution = tree.resolve(command.tag);
    let Some(group) = resolution.id() else {
        return Refused(UnknownTag(command.tag));
    };
    if !tree.node(group).is_some_and(|n| n.is_child()) {
        return Refused(NotChild(command.tag));
    }
    if command.kind == OverrideKind::Add && matches!(resolution, Resolution::Retired(_)) {
        return Refused(Retired(command.tag));
    }
    let mut overrides = Vec::with_capacity(state.overrides.len() + 1);
    for stored in &state.overrides {
        match tree.resolve(stored.tag).id() {
            None => return Refused(InvalidFacts),
            Some(canonical) if canonical == group => {}
            Some(_) => overrides.push(*stored),
        }
    }
    let action = match command.kind {
        OverrideKind::Add => Some(OverrideAction::Add),
        OverrideKind::Exclude => Some(OverrideAction::Exclude),
        OverrideKind::Clear => None,
    };
    if let Some(action) = action {
        overrides.push(Override { tag: group, action });
    }
    // A set comparison: storage returns the list in its own order, and no identity carries two
    // overrides, so "same length, every element stored" is "same overrides".
    let changed = overrides.len() != state.overrides.len()
        || overrides.iter().any(|o| !state.overrides.contains(o));
    Accepted(OverrideWrite {
        version,
        group,
        overrides,
        changed,
    })
}

/// Whether the AI part is served (Epic §6 rollout switch). Withholding it keeps the author's
/// choice and every Admin override.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiVisibility {
    Shown,
    Withheld,
}

/// What discovery may read for one bound revision: canonical, active identities only. Readers
/// see canonical labels without any source badge (Q24); provenance stays with operators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    form: Option<TagId>,
    roots: Vec<TagId>,
    children: Vec<TagId>,
    parents: Vec<TagId>,
}

impl Classification {
    pub const fn form(&self) -> Option<TagId> {
        self.form
    }

    /// The author's root themes, canonical and in the author's order (Q07).
    pub fn roots(&self) -> &[TagId] {
        &self.roots
    }

    /// Effective children in identity order; the Reader orders its chips by catalog (#738).
    pub fn children(&self) -> &[TagId] {
        &self.children
    }

    /// Active parents of the effective children, in identity order. Discovery only: never an
    /// author tag, never in the metadata digest.
    pub fn parents(&self) -> &[TagId] {
        &self.parents
    }

    /// Whether a canonical filter identity selects this work (Q12): a form only by itself, a
    /// root directly or through any effective child of it, a child only by itself. A work
    /// matching through several paths is still one work.
    pub fn matches(&self, filter: TagId) -> bool {
        self.form == Some(filter)
            || self.roots.contains(&filter)
            || self.parents.contains(&filter)
            || self.children.contains(&filter)
    }
}

/// Projects the bound author snapshot and the same revision's AI/Admin state onto canonical,
/// active identities. Retired identities (directly or at the end of a merge chain) are hidden;
/// an identity missing from the tree, or an author tag in the wrong place, is corruption.
pub fn classify(
    author: &WorkTags,
    state: &RevisionClassification,
    tree: &CatalogTree,
    ai: AiVisibility,
) -> Result<Classification, CatalogIntegrity> {
    let ai_part: &[TagId] = match ai {
        AiVisibility::Shown => &state.ai,
        AiVisibility::Withheld => &[],
    };
    classify_sources(author, ai_part, &state.overrides, tree)
}

/// The same projection from the sources a public read loads (#737): the AI set it may serve
/// (empty when withheld or when no AI source exists) and the revision's effective overrides.
/// A read needs neither the generation nor the override version, which fence writes only.
pub fn classify_sources(
    author: &WorkTags,
    ai: &[TagId],
    overrides: &[Override],
    tree: &CatalogTree,
) -> Result<Classification, CatalogIntegrity> {
    let shown =
        |id: TagId, want: fn(TagLevel) -> bool| -> Result<Option<TagId>, CatalogIntegrity> {
            match tree.resolve(id) {
                Resolution::Unknown => Err(CatalogIntegrity),
                Resolution::Retired(_) => Ok(None),
                Resolution::Active(canonical) => {
                    let node = tree.node(canonical).ok_or(CatalogIntegrity)?;
                    if want(node.level()) {
                        Ok(Some(canonical))
                    } else {
                        Err(CatalogIntegrity)
                    }
                }
            }
        };
    let form = match author.form() {
        None => None,
        Some(id) => shown(id, |level| level == TagLevel::Form)?,
    };
    let mut roots = Vec::with_capacity(author.themes().len());
    for id in author.themes() {
        if let Some(root) = shown(*id, |level| level == TagLevel::Root)?
            && !roots.contains(&root)
        {
            roots.push(root);
        }
    }
    let is_child = |level| matches!(level, TagLevel::Child { .. });
    let mut excluded = BTreeSet::new();
    for o in overrides
        .iter()
        .filter(|o| o.action == OverrideAction::Exclude)
    {
        // Excluding a retired identity is moot but lawful; it still has to exist.
        excluded.insert(tree.resolve(o.tag).id().ok_or(CatalogIntegrity)?);
    }
    let added = overrides
        .iter()
        .filter(|o| o.action == OverrideAction::Add)
        .map(|o| o.tag);
    let mut children = BTreeSet::new();
    let mut parents = BTreeSet::new();
    for id in ai.iter().copied().chain(added) {
        let Some(child) = shown(id, is_child)? else {
            continue;
        };
        if excluded.contains(&child) {
            continue;
        }
        let parent = tree
            .node(child)
            .and_then(|n| n.parent)
            .ok_or(CatalogIntegrity)?;
        children.insert(child);
        parents.insert(parent);
    }
    Ok(Classification {
        form,
        roots,
        children: children.into_iter().collect(),
        parents: parents.into_iter().collect(),
    })
}

/// Most child chips a card or the Reader shows (#737). A display bound only: every effective
/// child still makes the work match, and neither the AI bound nor Admin commands depend on it.
pub const MAX_CHILD_CHIPS: usize = 3;

/// The child chips of `classification`: its effective children with their current catalog rows,
/// in catalog order (folded label, slug, identity), at most [`MAX_CHILD_CHIPS`]. A child missing
/// from `catalog`, or a row that is not an active child, is corruption.
pub fn child_chips<'a>(
    classification: &Classification,
    catalog: &'a [CatalogTag],
) -> Result<Vec<&'a CatalogTag>, CatalogIntegrity> {
    let mut chips = classification
        .children
        .iter()
        .map(|id| {
            catalog
                .iter()
                .find(|t| t.id() == *id && t.parent().is_some() && t.status().is_active())
                .ok_or(CatalogIntegrity)
        })
        .collect::<Result<Vec<_>, _>>()?;
    chips.sort_by_cached_key(|tag| catalog_order(tag));
    chips.truncate(MAX_CHILD_CHIPS);
    Ok(chips)
}

/// The tree that resolves a read's catalog rows: every merge chain row and the parent of every
/// child among them. Successor hints are dropped: resolution never follows them (Q22), and a read
/// does not load their rows.
pub fn resolution_tree(catalog: &[CatalogTag]) -> Result<CatalogTree, CatalogIntegrity> {
    let nodes = catalog
        .iter()
        .map(|tag| {
            let mut node = TreeNode::lift(tag.facts());
            if let TagStatus::Retired { .. } = node.state {
                node.state = TagStatus::Retired { successor: None };
            }
            node
        })
        .collect();
    CatalogTree::restore(nodes).map_err(|_| CatalogIntegrity)
}
