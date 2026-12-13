//! Taxonomy V2 catalog tree (Epic #734 PR 01; Q02/Q03, Q20–Q22): where each identity sits and
//! what an old identity resolves to after merges.
//!
//! Forms are flat. A theme is a root or the child of exactly one root theme: no form parent, no
//! third level, no self-parent, no cycle, and "many parents" is unrepresentable once restored.
//! Themes are never re-parented and identities are never reused. A merge unifies resolution:
//! the source keeps its identity, slugs, snapshots and audit, and resolves to the target, so a
//! chain of merges resolves to one identity and retiring that identity makes every old path
//! resolve as retired. Retire never reassigns anything to its successor (a hint only).
//!
//! The decisions are pure. [`decide_tree_change`] works on a restored tree; the catalog's
//! transaction (#736) applies the same per-change rules ([`admit_placement`], [`admit_merge`],
//! [`admit_retire`]) to the rows it locked (subject, parent, target, successor and whether the
//! subject has child rows). The names (one slug namespace for every level) stay with
//! [`super::catalog`].

use std::collections::BTreeMap;

use super::catalog::{SuccessorError, TagFacet, TagFacts, TagStatus};
use crate::domain::ids::TagId;

/// Lifecycle of a catalog identity in the V2 tree: `Active`, `Retired { successor }` (blocks new
/// attachment and hides the tag from public chips and results, Q22; the successor is a hint) or
/// `Merged { into }` (resolves to `into`, Q21; never active again). Stored as `tags.status`
/// and `tags.merged_into` (#736); the same type as the catalog row's [`TagStatus`].
pub type TagState = TagStatus;

/// Where an identity sits (Q02/Q03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagLevel {
    Form,
    Root,
    Child { parent: TagId },
}

/// One catalog identity as the tree sees it; names and descriptions stay in the catalog row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeNode {
    pub id: TagId,
    pub facet: TagFacet,
    pub parent: Option<TagId>,
    pub state: TagState,
}

impl TreeNode {
    /// A V1 row: forms and themes without a parent. Upgrading to V2 makes every V1 theme a root
    /// and keeps every form as it is.
    pub fn lift(facts: TagFacts) -> Self {
        Self {
            id: facts.id,
            facet: facts.facet,
            parent: facts.parent,
            state: facts.status,
        }
    }

    pub const fn level(&self) -> TagLevel {
        match (self.facet, self.parent) {
            (TagFacet::Form, _) => TagLevel::Form,
            (TagFacet::Theme, None) => TagLevel::Root,
            (TagFacet::Theme, Some(parent)) => TagLevel::Child { parent },
        }
    }

    pub const fn is_child(&self) -> bool {
        matches!(self.level(), TagLevel::Child { .. })
    }
}

/// Why stored nodes do not form a lawful tree. No accepted change produces any of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TreeIntegrity {
    #[error("tag {0} appears twice")]
    DuplicateNode(TagId),
    #[error("tag {0} has more than one parent")]
    MultipleParents(TagId),
    #[error("form {0} has a parent")]
    FormHasParent(TagId),
    #[error("tag {0} is its own parent")]
    SelfParent(TagId),
    #[error("tag {child} names unknown parent {parent}")]
    UnknownParent { child: TagId, parent: TagId },
    #[error("tag {child} sits under form {parent}")]
    FormParent { child: TagId, parent: TagId },
    #[error("tag {child} sits under child {parent} (third level)")]
    ParentIsChild { child: TagId, parent: TagId },
    #[error("tags {child} and {parent} are each other's parent")]
    Cycle { child: TagId, parent: TagId },
    #[error("tag {child} is not allowed under {parent} in its current state")]
    InactiveParent { child: TagId, parent: TagId },
    #[error("tag {tag} is merged into an invalid target {target}")]
    InvalidMerge { tag: TagId, target: TagId },
    #[error("merges starting at {0} never reach an unmerged tag")]
    MergeCycle(TagId),
    #[error("tag {tag} names an invalid successor {successor}")]
    InvalidSuccessor { tag: TagId, successor: TagId },
}

/// What an identity resolves to after following merges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Active(TagId),
    /// The end of the merge chain is retired: old paths answer "retired", never a successor.
    Retired(TagId),
    Unknown,
}

impl Resolution {
    pub const fn id(self) -> Option<TagId> {
        match self {
            Self::Active(id) | Self::Retired(id) => Some(id),
            Self::Unknown => None,
        }
    }
}

/// A set of nodes that satisfies every tree invariant.
/// ```compile_fail
/// use vink_app_core::domain::taxonomy::CatalogTree;
/// let tree = CatalogTree { nodes: Default::default() };
/// ```
/// Lawful twin: the only way in is the checked restore.
/// ```
/// use vink_app_core::domain::taxonomy::CatalogTree;
/// let tree = CatalogTree::restore(Vec::new()).unwrap();
/// assert!(tree.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogTree {
    nodes: BTreeMap<TagId, TreeNode>,
}

impl CatalogTree {
    /// Storage reconstruction; fails closed on the first broken invariant.
    pub fn restore(nodes: Vec<TreeNode>) -> Result<Self, TreeIntegrity> {
        let mut map = BTreeMap::new();
        for node in nodes {
            if let Some(seen) = map.insert(node.id, node) {
                return Err(if seen.parent == node.parent {
                    TreeIntegrity::DuplicateNode(node.id)
                } else {
                    TreeIntegrity::MultipleParents(node.id)
                });
            }
        }
        let tree = Self { nodes: map };
        for node in tree.nodes.values() {
            tree.check_placement(node)?;
            tree.check_state(node)?;
        }
        for id in tree.nodes.keys() {
            if tree.resolve(*id) == Resolution::Unknown {
                return Err(TreeIntegrity::MergeCycle(*id));
            }
        }
        Ok(tree)
    }

    fn check_placement(&self, node: &TreeNode) -> Result<(), TreeIntegrity> {
        use TreeIntegrity::*;
        let child = node.id;
        let Some(parent) = node.parent else {
            return Ok(());
        };
        if node.facet == TagFacet::Form {
            return Err(FormHasParent(child));
        }
        if parent == child {
            return Err(SelfParent(child));
        }
        let Some(up) = self.nodes.get(&parent) else {
            return Err(UnknownParent { child, parent });
        };
        match up.parent {
            _ if up.facet == TagFacet::Form => Err(FormParent { child, parent }),
            Some(grand) if grand == child => Err(Cycle { child, parent }),
            Some(_) => Err(ParentIsChild { child, parent }),
            // A merged root never had children; an active child needs an active parent.
            None => match (up.state, node.state) {
                (TagState::Merged { .. }, _) | (TagState::Retired { .. }, TagState::Active) => {
                    Err(InactiveParent { child, parent })
                }
                _ => Ok(()),
            },
        }
    }

    fn check_state(&self, node: &TreeNode) -> Result<(), TreeIntegrity> {
        match node.state {
            TagState::Active => Ok(()),
            TagState::Retired { successor: None } => Ok(()),
            TagState::Retired {
                successor: Some(successor),
            } => {
                let lawful = successor != node.id
                    && self
                        .nodes
                        .get(&successor)
                        .is_some_and(|s| s.facet == node.facet);
                lawful.then_some(()).ok_or(TreeIntegrity::InvalidSuccessor {
                    tag: node.id,
                    successor,
                })
            }
            TagState::Merged { into } => {
                let lawful = self
                    .nodes
                    .get(&into)
                    .is_some_and(|target| merge_shape(node, target).is_ok())
                    && !self.has_children(node.id);
                lawful.then_some(()).ok_or(TreeIntegrity::InvalidMerge {
                    tag: node.id,
                    target: into,
                })
            }
        }
    }

    pub fn node(&self, id: TagId) -> Option<&TreeNode> {
        self.nodes.get(&id)
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Child rows of `root` in any state, in identity order.
    pub fn children(&self, root: TagId) -> impl Iterator<Item = &TreeNode> {
        self.nodes.values().filter(move |n| n.parent == Some(root))
    }

    fn has_children(&self, root: TagId) -> bool {
        self.children(root).next().is_some()
    }

    /// Follows merges to the identity `id` stands for now. Bounded by the node count; a restored
    /// tree has no merge cycle, so `Unknown` means only "not in this tree".
    pub fn resolve(&self, id: TagId) -> Resolution {
        let mut current = id;
        for _ in 0..=self.nodes.len() {
            let Some(node) = self.nodes.get(&current) else {
                return Resolution::Unknown;
            };
            match node.state {
                TagState::Active => return Resolution::Active(current),
                TagState::Retired { .. } => return Resolution::Retired(current),
                TagState::Merged { into } => current = into,
            }
        }
        Resolution::Unknown
    }
}

/// A change to the shape or lifecycle of the tree. Names, descriptions and the catalog version
/// stay with [`super::catalog::decide_catalog_change`]; #736 runs both in one transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeChange {
    /// A form or root (`parent: None`), or a child theme under an existing root (Q03).
    Add {
        id: TagId,
        facet: TagFacet,
        parent: Option<TagId>,
    },
    /// Unify resolution of `source` into `target` (Q21).
    Merge { source: TagId, target: TagId },
    /// Stop new attachment (Q22); `successor` is a hint only.
    Retire { id: TagId, successor: Option<TagId> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeRefusal {
    SameTag,
    SourceNotActive,
    TargetNotActive,
    OtherFacet,
    /// A root and a child never merge (same level only).
    OtherLevel,
    /// Two children merge only under the same parent.
    OtherParent,
    /// A root that ever had a child is not a merge source; its children would need a new parent.
    SourceHasChildren,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeRefusal {
    UnknownTag(TagId),
    TagIdTaken,
    FormUnderParent,
    ParentIsForm,
    /// The parent is itself a child: the new theme would be a third level.
    ParentIsChild,
    ParentNotActive,
    Merge(MergeRefusal),
    NotActive,
    /// A parent with an active child cannot be retired; retire or merge the children first.
    HasActiveChildren,
    InvalidSuccessor(SuccessorError),
    /// The result would break a tree invariant: the adapter restored too few nodes (for example
    /// not every child of a merge source). Fail closed; not an operator-facing rule.
    Integrity(TreeIntegrity),
}

fn merge_shape(source: &TreeNode, target: &TreeNode) -> Result<(), MergeRefusal> {
    if source.id == target.id {
        return Err(MergeRefusal::SameTag);
    }
    if source.facet != target.facet {
        return Err(MergeRefusal::OtherFacet);
    }
    match (source.level(), target.level()) {
        (TagLevel::Child { parent: a }, TagLevel::Child { parent: b }) if a != b => {
            Err(MergeRefusal::OtherParent)
        }
        (TagLevel::Child { .. }, TagLevel::Child { .. })
        | (TagLevel::Root, TagLevel::Root)
        | (TagLevel::Form, TagLevel::Form) => Ok(()),
        _ => Err(MergeRefusal::OtherLevel),
    }
}

/// Whether a new tag of `facet` may sit under `parent` (Q02/Q03): forms and roots take no
/// parent; a child theme needs an active root. `found` is the node of `parent` (a node with
/// another identity counts as missing).
pub fn admit_placement(
    facet: TagFacet,
    parent: Option<TagId>,
    found: Option<&TreeNode>,
) -> Result<(), TreeRefusal> {
    let Some(parent) = parent else {
        return Ok(());
    };
    if facet == TagFacet::Form {
        return Err(TreeRefusal::FormUnderParent);
    }
    let up = found
        .filter(|node| node.id == parent)
        .ok_or(TreeRefusal::UnknownTag(parent))?;
    match up.level() {
        TagLevel::Form => Err(TreeRefusal::ParentIsForm),
        TagLevel::Child { .. } => Err(TreeRefusal::ParentIsChild),
        TagLevel::Root if !up.state.is_active() => Err(TreeRefusal::ParentNotActive),
        TagLevel::Root => Ok(()),
    }
}

/// Whether `source` may merge into `target` (Q21): two different active identities of the same
/// facet and level, two children under the same parent, and a source that never had a child
/// (`source_has_children` counts retired and merged children too).
pub fn admit_merge(
    source: &TreeNode,
    target: &TreeNode,
    source_has_children: bool,
) -> Result<(), MergeRefusal> {
    if source.id == target.id {
        return Err(MergeRefusal::SameTag);
    }
    if !source.state.is_active() {
        return Err(MergeRefusal::SourceNotActive);
    }
    if !target.state.is_active() {
        return Err(MergeRefusal::TargetNotActive);
    }
    merge_shape(source, target)?;
    if source_has_children {
        return Err(MergeRefusal::SourceHasChildren);
    }
    Ok(())
}

/// Whether `node` may be retired (Q22): it is active, has no active child and names a lawful
/// successor hint (another active identity of the same facet) if any. `found` is the node of
/// `successor`.
pub fn admit_retire(
    node: &TreeNode,
    has_active_children: bool,
    successor: Option<TagId>,
    found: Option<&TreeNode>,
) -> Result<(), TreeRefusal> {
    if !node.state.is_active() {
        return Err(TreeRefusal::NotActive);
    }
    if has_active_children {
        return Err(TreeRefusal::HasActiveChildren);
    }
    if let Some(named) = successor {
        let invalid = |e| Err(TreeRefusal::InvalidSuccessor(e));
        match found.filter(|s| s.id == named) {
            _ if named == node.id => return invalid(SuccessorError::SelfReference),
            None => return invalid(SuccessorError::Unknown),
            Some(s) if !s.state.is_active() => return invalid(SuccessorError::Retired),
            Some(s) if s.facet != node.facet => return invalid(SuccessorError::OtherFacet),
            Some(_) => {}
        }
    }
    Ok(())
}

/// The sole tree transition: the next tree, or why the change is refused. Re-validates every
/// invariant of the result, so a refusal path cannot leave a half-applied tree behind.
pub fn decide_tree_change(
    tree: &CatalogTree,
    change: &TreeChange,
) -> Result<CatalogTree, TreeRefusal> {
    let mut nodes = tree.nodes.clone();
    match *change {
        TreeChange::Add { id, facet, parent } => {
            if nodes.contains_key(&id) {
                return Err(TreeRefusal::TagIdTaken);
            }
            admit_placement(facet, parent, parent.and_then(|p| tree.node(p)))?;
            let state = TagState::Active;
            nodes.insert(
                id,
                TreeNode {
                    id,
                    facet,
                    parent,
                    state,
                },
            );
        }
        TreeChange::Merge { source, target } => {
            let from = tree.node(source).ok_or(TreeRefusal::UnknownTag(source))?;
            let to = tree.node(target).ok_or(TreeRefusal::UnknownTag(target))?;
            // History included: retired and merged children still name this root as parent.
            admit_merge(from, to, tree.has_children(source)).map_err(TreeRefusal::Merge)?;
            let merged = TagState::Merged { into: target };
            nodes.insert(
                source,
                TreeNode {
                    state: merged,
                    ..*from
                },
            );
        }
        TreeChange::Retire { id, successor } => {
            let node = tree.node(id).ok_or(TreeRefusal::UnknownTag(id))?;
            let active_children = tree.children(id).any(|c| c.state.is_active());
            admit_retire(
                node,
                active_children,
                successor,
                successor.and_then(|s| tree.node(s)),
            )?;
            let retired = TagState::Retired { successor };
            nodes.insert(
                id,
                TreeNode {
                    state: retired,
                    ..*node
                },
            );
        }
    }
    // Every rule above is decided before the write; the re-check guards the invariants
    // themselves (a lawful change on a lawful tree always passes).
    CatalogTree::restore(nodes.into_values().collect()).map_err(TreeRefusal::Integrity)
}
