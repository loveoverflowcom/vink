//! The curated catalog (CHOICE-03 A): operators create, rename, describe, alias and retire
//! tags; authors only choose existing ones. Proposals are not part of the pilot (Q25).
//!
//! Taxonomy V2 (Epic #734, Q02/Q03): a theme is either a root or the child of exactly one root;
//! forms stay flat. [`CatalogTag::under`] places a theme under its parent. The tree-wide rules
//! (no third level, merge, retire with children) live in [`super::tree`]; this module keeps the
//! name rules shared by every level: one slug namespace, renames that keep the identity.
//!
//! Slug invariant: once a slug names a tag (as its canonical name, an alias or a former name),
//! it names that tag forever. Renaming keeps the identity and turns the old slug into a former
//! name that still resolves (redirect); an alias always points at an active canonical tag, so
//! chains, cycles and self-aliases cannot be expressed; retiring keeps every reference and
//! offers an optional successor hint without rewriting anything. A V2 merge
//! ([`CatalogChange::Merge`], Q21) unifies how an identity resolves; it moves no slug, and
//! rewriting history is not an operation. The database must still enforce slug uniqueness:
//! [`decide_catalog_change`] decides on facts the adapter read under its locks.
//!
//! The tree rules a change touches (where a child may sit, which merges and retirements are
//! lawful) are the same functions [`super::tree::decide_tree_change`] uses
//! ([`super::tree::admit_placement`], [`super::tree::admit_merge`], [`super::tree::admit_retire`]),
//! applied to the rows the adapter locked instead of a whole tree (#736).

use super::text::{SearchKey, TagDescription, TagLabel, TagQuery, TagSlug};
use super::tree::{TreeNode, TreeRefusal, admit_merge, admit_placement, admit_retire};
use crate::domain::ids::TagId;

/// The closed set of tag groups (CHOICE-01 B, bounded). A facet is fixed when a tag is created.
/// Adding a facet is a reviewed code change, not catalog data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TagFacet {
    /// Dạng bài: thơ, tản văn, truyện ngắn… At most one per work (the slot is an `Option`).
    Form,
    /// Chủ đề: ký ức, gia đình, đô thị… Up to [`super::MAX_THEMES_PER_WORK`] per work.
    Theme,
}

/// Lifecycle of a catalog identity (V1 `Active`/`Retired`; Taxonomy V2 adds `Merged`, #736).
/// The tree calls the same type [`super::tree::TagState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagStatus {
    Active,
    /// Not offered for new use; hidden from public chips and results (Q22). `successor` is a
    /// hint for authors, never applied automatically.
    Retired {
        successor: Option<TagId>,
    },
    /// Resolves to `into` (Q21). The identity keeps its slugs, snapshots and audit and is never
    /// active again; like a retired tag it may stay where an author already has it, never be
    /// added.
    Merged {
        into: TagId,
    },
}

impl TagStatus {
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }
}

positive_token!(
    /// Optimistic-concurrency version of the whole catalog. Every accepted change, including a
    /// same-state one, advances it; a command carrying an older version is a conflict.
    CatalogVersion
);

/// What assignment needs to know about one tag; the adapter can load it without any text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagFacts {
    pub id: TagId,
    pub facet: TagFacet,
    pub status: TagStatus,
    /// The root a child theme sits under (Q03). `None` for forms and root themes; storage
    /// without the V2 tree (before #736) has only those, which is exactly the upgrade rule.
    pub parent: Option<TagId>,
}

/// One canonical tag row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogTag {
    id: TagId,
    facet: TagFacet,
    label: TagLabel,
    slug: TagSlug,
    description: Option<TagDescription>,
    status: TagStatus,
    parent: Option<TagId>,
}

impl CatalogTag {
    /// Storage reconstruction of a form or root theme. Fails closed when the stored slug is not
    /// the label's slug or a tag names itself as successor or merge target; these are states no
    /// accepted change produces. A child theme is [`Self::under`] its parent.
    pub fn restore(
        id: TagId,
        facet: TagFacet,
        label: TagLabel,
        slug: TagSlug,
        description: Option<TagDescription>,
        status: TagStatus,
    ) -> Option<Self> {
        let self_reference = match status {
            TagStatus::Active => false,
            TagStatus::Retired { successor } => successor == Some(id),
            TagStatus::Merged { into } => into == id,
        };
        (label.slug() == slug && !self_reference).then_some(Self {
            id,
            facet,
            label,
            slug,
            description,
            status,
            parent: None,
        })
    }

    /// The same tag as a child theme of `parent` (Q03). `None` for a form or a self-parent; the
    /// parent's own placement is a tree rule ([`super::tree::CatalogTree::restore`]).
    pub fn under(self, parent: TagId) -> Option<Self> {
        (self.facet == TagFacet::Theme && parent != self.id).then_some(Self {
            parent: Some(parent),
            ..self
        })
    }

    pub const fn id(&self) -> TagId {
        self.id
    }

    pub const fn facet(&self) -> TagFacet {
        self.facet
    }

    pub fn label(&self) -> &TagLabel {
        &self.label
    }

    pub fn slug(&self) -> &TagSlug {
        &self.slug
    }

    pub fn description(&self) -> Option<&TagDescription> {
        self.description.as_ref()
    }

    pub const fn status(&self) -> TagStatus {
        self.status
    }

    pub const fn parent(&self) -> Option<TagId> {
        self.parent
    }

    pub const fn facts(&self) -> TagFacts {
        TagFacts {
            id: self.id,
            facet: self.facet,
            status: self.status,
            parent: self.parent,
        }
    }
}

/// Another spelling that resolves to a canonical tag (`Hồi ức` → `Ký ức`). Curated, never
/// inferred from similar meaning or from a shared search key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagAlias {
    label: TagLabel,
    slug: TagSlug,
    target: TagId,
}

impl TagAlias {
    /// Storage reconstruction; the stored slug must be the label's slug.
    pub fn restore(label: TagLabel, slug: TagSlug, target: TagId) -> Option<Self> {
        (label.slug() == slug).then_some(Self {
            label,
            slug,
            target,
        })
    }

    pub fn label(&self) -> &TagLabel {
        &self.label
    }

    pub fn slug(&self) -> &TagSlug {
        &self.slug
    }

    pub const fn target(&self) -> TagId {
        self.target
    }
}

/// How a slug names its tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlugKind {
    Canonical,
    Alias,
    /// A slug the tag had before a rename; it keeps resolving to the tag.
    Former,
}

/// The current holder of a slug, as the adapter read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlugHolder {
    pub tag: TagId,
    pub kind: SlugKind,
}

/// A slug row to write. `tag` is always the changed tag; `replaces` is `None` for a new row or
/// the kind of the existing row of the same tag. No write moves a slug to another tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlugWrite {
    pub slug: TagSlug,
    pub tag: TagId,
    pub kind: NameKind,
    pub replaces: Option<SlugKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameKind {
    Canonical,
    Alias(TagLabel),
    Former,
}

impl NameKind {
    pub const fn slug_kind(&self) -> SlugKind {
        match self {
            Self::Canonical => SlugKind::Canonical,
            Self::Alias(_) => SlugKind::Alias,
            Self::Former => SlugKind::Former,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogChange {
    /// `id` comes from [`TagId::generate`] on the server. `parent: None` makes a form or a root
    /// theme; `Some(root)` a child theme under an active root (Q03).
    Create {
        id: TagId,
        facet: TagFacet,
        label: TagLabel,
        description: Option<TagDescription>,
        parent: Option<TagId>,
    },
    /// New display label; the slug follows the label and the old slug becomes a former name.
    Rename {
        id: TagId,
        label: TagLabel,
    },
    Describe {
        id: TagId,
        description: Option<TagDescription>,
    },
    AddAlias {
        target: TagId,
        label: TagLabel,
    },
    Retire {
        id: TagId,
        successor: Option<TagId>,
    },
    /// Unify resolution of `source` into `target` (Q21): the source keeps its identity and
    /// slugs; nothing that names it is rewritten.
    Merge {
        source: TagId,
        target: TagId,
    },
}

impl CatalogChange {
    /// The tag whose row the adapter loads as [`CatalogFacts::subject`].
    pub const fn subject(&self) -> TagId {
        match self {
            Self::Create { id, .. }
            | Self::Rename { id, .. }
            | Self::Describe { id, .. }
            | Self::Retire { id, .. } => *id,
            Self::AddAlias { target, .. } => *target,
            Self::Merge { source, .. } => *source,
        }
    }

    /// The slug whose holder the adapter loads as [`CatalogFacts::slug_holder`], if any.
    pub fn claimed_slug(&self) -> Option<TagSlug> {
        match self {
            Self::Create { label, .. }
            | Self::Rename { label, .. }
            | Self::AddAlias { label, .. } => Some(label.slug()),
            Self::Describe { .. } | Self::Retire { .. } | Self::Merge { .. } => None,
        }
    }

    /// The successor whose facts the adapter loads as [`CatalogFacts::successor`], if any.
    pub const fn successor(&self) -> Option<TagId> {
        match self {
            Self::Retire { successor, .. } => *successor,
            _ => None,
        }
    }

    /// The root whose facts the adapter loads as [`CatalogFacts::parent`], if any.
    pub const fn parent(&self) -> Option<TagId> {
        match self {
            Self::Create { parent, .. } => *parent,
            _ => None,
        }
    }

    /// The merge target whose facts the adapter loads as [`CatalogFacts::target`], if any.
    pub const fn target(&self) -> Option<TagId> {
        match self {
            Self::Merge { target, .. } => Some(*target),
            _ => None,
        }
    }
}

/// Child rows of the change's subject, as the adapter counted them under its locks. `any`
/// includes retired and merged children (history): such a root is never a merge source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChildRows {
    pub any: bool,
    pub active: bool,
}

impl ChildRows {
    pub const NONE: Self = Self {
        any: false,
        active: false,
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogCommand {
    pub expected: CatalogVersion,
    pub change: CatalogChange,
}

/// Server-owned facts, read in the change's transaction. The decision checks that they belong
/// to the command; it cannot check that they are current.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogFacts {
    /// The actor's current curator authority (an operator entrypoint or a grant, chosen by #97).
    pub can_curate: bool,
    pub version: CatalogVersion,
    /// Row of [`CatalogChange::subject`].
    pub subject: Option<CatalogTag>,
    /// Holder of [`CatalogChange::claimed_slug`]; `None` for changes that claim no slug.
    pub slug_holder: Option<SlugHolder>,
    /// Facts of [`CatalogChange::successor`]; `None` when no successor is named.
    pub successor: Option<TagFacts>,
    /// Facts of [`CatalogChange::parent`]; `None` when no parent is named.
    pub parent: Option<TagFacts>,
    /// Facts of [`CatalogChange::target`]; `None` when no target is named.
    pub target: Option<TagFacts>,
    /// Child rows of the subject (read for retire and merge; [`ChildRows::NONE`] otherwise).
    pub children: ChildRows,
}

/// An accepted change: the next catalog version, the subject's new row if it changed and the
/// slug rows to write. All of it commits together or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogWrite {
    version: CatalogVersion,
    tag: Option<CatalogTag>,
    slugs: Vec<SlugWrite>,
}

impl CatalogWrite {
    pub const fn version(&self) -> CatalogVersion {
        self.version
    }

    pub fn tag(&self) -> Option<&CatalogTag> {
        self.tag.as_ref()
    }

    pub fn slugs(&self) -> &[SlugWrite] {
        &self.slugs
    }

    /// `false` for a same-state change, which still advances the version.
    pub fn changed(&self) -> bool {
        self.tag.is_some() || !self.slugs.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuccessorError {
    SelfReference,
    Unknown,
    Retired,
    OtherFacet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogRefusal {
    NotCurator,
    UnknownTag,
    TagIdTaken,
    /// The slug already names `holder` (canonically, as an alias or as a former name).
    SlugTaken {
        holder: TagId,
    },
    /// Retired tags accept no rename, description, alias or second retirement in the pilot.
    Retired,
    /// Merged tags are terminal as well; their names keep resolving to `into`.
    Merged {
        into: TagId,
    },
    /// A tree rule (Q02/Q03, Q21, Q22): placement of a child, a merge or retiring a root that
    /// still has active children.
    Tree(TreeRefusal),
    /// The alias would spell the target's own canonical name.
    AliasIsCanonicalName,
    InvalidSuccessor(SuccessorError),
    /// The facts do not belong to the command. Fail closed; not a curator-facing error.
    InvalidFacts,
    VersionExhausted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogOutcome {
    Accepted(CatalogWrite),
    /// Nothing written; re-read the catalog instead of resubmitting with a refreshed version.
    Conflict {
        current: CatalogVersion,
    },
    Refused(CatalogRefusal),
}

/// The sole catalog transition. Typed facts do not prove where they came from: the adapter
/// loads them under the change's locks and enforces slug uniqueness itself.
pub fn decide_catalog_change(command: &CatalogCommand, facts: &CatalogFacts) -> CatalogOutcome {
    use CatalogOutcome::{Accepted, Conflict, Refused};
    use CatalogRefusal::*;
    if !facts.can_curate {
        return Refused(NotCurator);
    }
    let change = &command.change;
    let foreign_subject = facts
        .subject
        .as_ref()
        .is_some_and(|tag| tag.id != change.subject());
    let foreign_successor = match (change.successor(), facts.successor) {
        (Some(named), Some(found)) => found.id != named,
        (None, Some(_)) => true,
        _ => false,
    };
    let stray_holder = change.claimed_slug().is_none() && facts.slug_holder.is_some();
    let foreign = |named: Option<TagId>, found: Option<TagFacts>| match (named, found) {
        (Some(named), Some(found)) => found.id != named,
        (None, Some(_)) => true,
        _ => false,
    };
    let foreign_parent = foreign(change.parent(), facts.parent);
    let foreign_target = foreign(change.target(), facts.target);
    let impossible_children = facts.children.active && !facts.children.any;
    if foreign_subject
        || foreign_successor
        || stray_holder
        || foreign_parent
        || foreign_target
        || impossible_children
    {
        return Refused(InvalidFacts);
    }
    if command.expected != facts.version {
        return Conflict {
            current: facts.version,
        };
    }
    // Decided before the change's own rules (as for draft tags), so no refusal path drops a
    // half-built write.
    let Some(version) = facts.version.next() else {
        return Refused(VersionExhausted);
    };
    let effect = match change {
        CatalogChange::Create {
            id,
            facet,
            label,
            description,
            parent,
        } => create(*id, *facet, label, description, *parent, facts),
        CatalogChange::Rename { label, .. } => {
            active(facts).and_then(|tag| rename(tag, label, facts))
        }
        CatalogChange::Describe { description, .. } => active(facts).map(|tag| {
            let changed = tag.description != *description;
            let next = changed.then(|| CatalogTag {
                description: description.clone(),
                ..tag.clone()
            });
            (next, Vec::new())
        }),
        CatalogChange::AddAlias { label, .. } => {
            active(facts).and_then(|tag| alias(tag, label, facts))
        }
        CatalogChange::Retire { successor, .. } => {
            active(facts).and_then(|tag| retire(tag, *successor, facts))
        }
        CatalogChange::Merge { target, .. } => merge(*target, facts),
    };
    match effect {
        Ok((tag, slugs)) => Accepted(CatalogWrite {
            version,
            tag,
            slugs,
        }),
        Err(refusal) => Refused(refusal),
    }
}

type Effect = Result<(Option<CatalogTag>, Vec<SlugWrite>), CatalogRefusal>;

fn active(facts: &CatalogFacts) -> Result<&CatalogTag, CatalogRefusal> {
    match &facts.subject {
        None => Err(CatalogRefusal::UnknownTag),
        Some(tag) => match tag.status {
            TagStatus::Active => Ok(tag),
            TagStatus::Retired { .. } => Err(CatalogRefusal::Retired),
            TagStatus::Merged { into } => Err(CatalogRefusal::Merged { into }),
        },
    }
}

fn node(facts: Option<TagFacts>) -> Option<TreeNode> {
    facts.map(TreeNode::lift)
}

fn create(
    id: TagId,
    facet: TagFacet,
    label: &TagLabel,
    description: &Option<TagDescription>,
    parent: Option<TagId>,
    facts: &CatalogFacts,
) -> Effect {
    if facts.subject.is_some() {
        return Err(CatalogRefusal::TagIdTaken);
    }
    match facts.slug_holder {
        // A slug held by a tag that does not exist contradicts the facts.
        Some(holder) if holder.tag == id => return Err(CatalogRefusal::InvalidFacts),
        Some(holder) => return Err(CatalogRefusal::SlugTaken { holder: holder.tag }),
        None => {}
    }
    admit_placement(facet, parent, node(facts.parent).as_ref()).map_err(CatalogRefusal::Tree)?;
    let slug = label.slug();
    let tag = CatalogTag {
        id,
        facet,
        label: label.clone(),
        slug: slug.clone(),
        description: description.clone(),
        status: TagStatus::Active,
        parent,
    };
    let write = SlugWrite {
        slug,
        tag: id,
        kind: NameKind::Canonical,
        replaces: None,
    };
    Ok((Some(tag), vec![write]))
}

fn rename(tag: &CatalogTag, label: &TagLabel, facts: &CatalogFacts) -> Effect {
    let slug = label.slug();
    let own = |kind| facts.slug_holder == Some(SlugHolder { tag: tag.id, kind });
    let next = CatalogTag {
        label: label.clone(),
        slug: slug.clone(),
        ..tag.clone()
    };
    if slug == tag.slug {
        // Same name, different spelling (case, spacing, punctuation): only the label changes.
        if !own(SlugKind::Canonical) {
            return Err(CatalogRefusal::InvalidFacts);
        }
        let changed = tag.label != *label;
        return Ok((changed.then_some(next), Vec::new()));
    }
    let claim = match facts.slug_holder {
        None => None,
        Some(holder) if holder.tag != tag.id => {
            return Err(CatalogRefusal::SlugTaken { holder: holder.tag });
        }
        // The tag has exactly one canonical slug, and it is not this one.
        Some(SlugHolder {
            kind: SlugKind::Canonical,
            ..
        }) => return Err(CatalogRefusal::InvalidFacts),
        // Taking back one of the tag's own former names or aliases keeps the slug invariant.
        Some(holder) => Some(holder.kind),
    };
    let writes = vec![
        SlugWrite {
            slug,
            tag: tag.id,
            kind: NameKind::Canonical,
            replaces: claim,
        },
        SlugWrite {
            slug: tag.slug.clone(),
            tag: tag.id,
            kind: NameKind::Former,
            replaces: Some(SlugKind::Canonical),
        },
    ];
    Ok((Some(next), writes))
}

fn alias(tag: &CatalogTag, label: &TagLabel, facts: &CatalogFacts) -> Effect {
    let slug = label.slug();
    let own = |kind| facts.slug_holder == Some(SlugHolder { tag: tag.id, kind });
    if slug == tag.slug {
        return if own(SlugKind::Canonical) {
            Err(CatalogRefusal::AliasIsCanonicalName)
        } else {
            Err(CatalogRefusal::InvalidFacts)
        };
    }
    let replaces = match facts.slug_holder {
        None => None,
        Some(holder) if holder.tag != tag.id => {
            return Err(CatalogRefusal::SlugTaken { holder: holder.tag });
        }
        Some(SlugHolder {
            kind: SlugKind::Canonical,
            ..
        }) => return Err(CatalogRefusal::InvalidFacts),
        // Re-spelling an existing alias or reviving a former name of the same tag.
        Some(holder) => Some(holder.kind),
    };
    let write = SlugWrite {
        slug,
        tag: tag.id,
        kind: NameKind::Alias(label.clone()),
        replaces,
    };
    Ok((None, vec![write]))
}

fn retire(tag: &CatalogTag, successor: Option<TagId>, facts: &CatalogFacts) -> Effect {
    let subject = TreeNode::lift(tag.facts());
    admit_retire(
        &subject,
        facts.children.active,
        successor,
        node(facts.successor).as_ref(),
    )
    .map_err(|refusal| match refusal {
        TreeRefusal::InvalidSuccessor(error) => CatalogRefusal::InvalidSuccessor(error),
        other => CatalogRefusal::Tree(other),
    })?;
    let next = CatalogTag {
        status: TagStatus::Retired { successor },
        ..tag.clone()
    };
    Ok((Some(next), Vec::new()))
}

fn merge(target: TagId, facts: &CatalogFacts) -> Effect {
    let source = facts.subject.as_ref().ok_or(CatalogRefusal::UnknownTag)?;
    let into = node(facts.target).ok_or(CatalogRefusal::Tree(TreeRefusal::UnknownTag(target)))?;
    admit_merge(&TreeNode::lift(source.facts()), &into, facts.children.any)
        .map_err(|refusal| CatalogRefusal::Tree(TreeRefusal::Merge(refusal)))?;
    let next = CatalogTag {
        status: TagStatus::Merged { into: target },
        ..source.clone()
    };
    Ok((Some(next), Vec::new()))
}

/// Integrity failure: facts that no accepted catalog change produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("catalog facts are inconsistent")]
pub struct CatalogIntegrity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlugResolution<'a> {
    Canonical(&'a CatalogTag),
    /// An alias or former slug of an active tag: answer with the tag's canonical slug.
    Redirect(&'a CatalogTag),
    /// Any slug of a retired tag. Nothing new is filed under it; the successor is a hint.
    Retired(&'a CatalogTag),
    /// Any slug of a merged tag: the caller follows the merge chain to its end, which answers
    /// as a redirect (active) or as retired (Q21, Q22).
    Merged(&'a CatalogTag),
    NotFound,
}

/// What a tag URL means. `holder` is the row of `slug`; `tag` is the tag it names.
pub fn resolve_slug<'a>(
    slug: &TagSlug,
    holder: Option<SlugHolder>,
    tag: Option<&'a CatalogTag>,
) -> Result<SlugResolution<'a>, CatalogIntegrity> {
    let (holder, tag) = match (holder, tag) {
        (None, None) => return Ok(SlugResolution::NotFound),
        (Some(holder), Some(tag)) if holder.tag == tag.id => (holder, tag),
        _ => return Err(CatalogIntegrity),
    };
    let canonical = tag.slug == *slug;
    if canonical != (holder.kind == SlugKind::Canonical) {
        return Err(CatalogIntegrity);
    }
    Ok(match (tag.status, holder.kind) {
        (TagStatus::Merged { .. }, _) => SlugResolution::Merged(tag),
        (TagStatus::Retired { .. }, _) => SlugResolution::Retired(tag),
        (TagStatus::Active, SlugKind::Canonical) => SlugResolution::Canonical(tag),
        (TagStatus::Active, _) => SlugResolution::Redirect(tag),
    })
}

/// What a slug stands for once merges are followed (Q21, Q22): a merged slug answers as a
/// redirect to the active `end` of its chain, or as that end retired; every other resolution is
/// returned as it is. `None` when the chain end was not read or is not a terminal state
/// (corruption). Tag URLs and discovery filters both resolve through here (#736, #737).
pub fn through_merges<'a>(
    resolution: SlugResolution<'a>,
    end: Option<&'a CatalogTag>,
) -> Option<SlugResolution<'a>> {
    match resolution {
        SlugResolution::Merged(_) => match end?.status {
            TagStatus::Active => end.map(SlugResolution::Redirect),
            TagStatus::Retired { .. } => end.map(SlugResolution::Retired),
            TagStatus::Merged { .. } => None,
        },
        other => Some(other),
    }
}

/// Most suggestions one lookup returns.
pub const MAX_SUGGESTIONS: usize = 10;

/// How a name matched a query, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchTier {
    /// Same slug: same letters and marks, any case or NFC/NFD spelling.
    Exact,
    /// Same accent-folded key (`ma` for `má`); a candidate, not the same name.
    Folded,
    /// The query starts the folded key or one of its words.
    Prefix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagMatch<'a> {
    pub tag: &'a CatalogTag,
    pub tier: MatchTier,
    /// Set when the best match was an alias spelling; the suggestion is still the canonical tag.
    pub via_alias: Option<&'a TagAlias>,
}

fn tier(query: &TagQuery, slug: &TagSlug, key: &SearchKey) -> Option<MatchTier> {
    if query.exact() == Some(slug) {
        Some(MatchTier::Exact)
    } else if key == query.key() {
        Some(MatchTier::Folded)
    } else if key.has_word_prefix(query.key()) {
        Some(MatchTier::Prefix)
    } else {
        None
    }
}

/// Ranks candidate tags and aliases (loaded by the adapter, e.g. by search-key prefix) for a
/// lookup. Active tags only; one suggestion per canonical tag; deterministic order: tier, label
/// before alias, folded label, slug, identity. Never fewer distinctions than the slug makes.
pub fn rank_matches<'a>(
    query: &TagQuery,
    tags: &'a [CatalogTag],
    aliases: &'a [TagAlias],
    limit: usize,
) -> Vec<TagMatch<'a>> {
    let mut found: Vec<TagMatch<'a>> = Vec::new();
    let mut offer =
        |candidate: TagMatch<'a>| match found.iter_mut().find(|m| m.tag.id == candidate.tag.id) {
            Some(best)
                if (candidate.tier, candidate.via_alias.is_some())
                    < (best.tier, best.via_alias.is_some()) =>
            {
                *best = candidate;
            }
            Some(_) => {}
            None => found.push(candidate),
        };
    for tag in tags.iter().filter(|t| t.status.is_active()) {
        if let Some(tier) = tier(query, &tag.slug, &tag.label.search_key()) {
            offer(TagMatch {
                tag,
                tier,
                via_alias: None,
            });
        }
    }
    for alias in aliases {
        let Some(tag) = tags
            .iter()
            .find(|t| t.id == alias.target && t.status.is_active())
        else {
            continue;
        };
        if let Some(tier) = tier(query, &alias.slug, &alias.label.search_key()) {
            offer(TagMatch {
                tag,
                tier,
                via_alias: Some(alias),
            });
        }
    }
    // Keys are computed once per suggestion, not once per comparison.
    found.sort_by_cached_key(|m| {
        (
            m.tier,
            m.via_alias.is_some(),
            m.tag.label.search_key(),
            m.tag.slug.clone(),
            m.tag.id,
        )
    });
    found.truncate(limit.min(MAX_SUGGESTIONS));
    found
}
