//! What may be published (ANL-03, ANL-07, ANL-08; "Riêng tư / ẩn ô" in the dictionary).
//!
//! **Primary suppression.** A views number is hidden when the works behind it are fewer than
//! [`MIN_WORKS`] or their authors fewer than [`MIN_AUTHORS`]. A return-rate cohort is hidden
//! below [`MIN_COHORT`] people, and a search group below [`MIN_SEARCH_REQUESTS`] requests.
//!
//! **Complementary suppression.** A partition publishes a total and its groups (taxonomy groups
//! including "Chưa phân loại", the days of a series, a short period inside a long one). If one
//! group were hidden, the total minus the visible groups would give it back. So the hidden set
//! of a partition is either empty or has at least two groups, and their combined remainder must
//! itself be safe to reveal: above zero, and a sample that passes the threshold. The remainder's
//! distinct works, authors or people are not known from the groups (an author or a reader can
//! appear in several), so the check is conservative: some single hidden group must reach each
//! threshold, because a union is at least as large as any of its parts. Visible groups are added
//! to the hidden set smallest first (ties by key) until the remainder is safe. When no group can
//! stay visible, only the total is published ("chỉ trả mức toàn site").
//!
//! The rule covers one-dimensional partitions. A caller must not publish a two-way table (group
//! by day) or overlapping partitions of the same total without running each through it.
//!
//! **Overlapping cells** ([`disclose_overlapping`], ANL-M-03). Root themes overlap: a work may
//! carry several, or none. Beside the total and a partition of it (the main groups), a theme cell
//! could isolate a few works through a difference (a theme minus another that covers all but one
//! of its works, the total minus a theme that covers all but one work, a theme minus a main
//! group). Every number derivable from the published cells by adding and subtracting them is a
//! combination of *atoms*: the works that share one class of the partition (a visible group, or
//! the hidden rest, which the total minus the visible groups gives back) and exactly one set of
//! the published theme cells. A set of works whose views follow from the published numbers is a
//! union of atoms. So the theme cells are published only when every atom passes the threshold;
//! otherwise the theme with the fewest views is withdrawn (ties by key), which merges atoms, and
//! the check runs again. The works and authors of an atom are lower bounds (works are disjoint
//! across atoms and add up; authors may repeat, so the largest part is taken), so the check can
//! only hide too much.

use std::collections::BTreeSet;

/// ANL-03: a views number needs at least this many works...
pub const MIN_WORKS: u64 = 5;
/// ...and at least this many authors behind it.
pub const MIN_AUTHORS: u64 = 3;
/// ANL-07: a return-rate cohort needs at least this many people.
pub const MIN_COHORT: u64 = 10;
/// ANL-08: a search group needs at least this many observed requests.
pub const MIN_SEARCH_REQUESTS: u64 = 20;

/// A views number and the distinct works and authors that contributed to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewsCell {
    pub views: u64,
    /// Works with at least one view in the cell.
    pub works: u64,
    /// Distinct authors of those works.
    pub authors: u64,
}

impl ViewsCell {
    /// ANL-03 for this cell alone.
    pub const fn passes(&self) -> bool {
        self.works >= MIN_WORKS && self.authors >= MIN_AUTHORS
    }

    /// Every contributing work has a view and an author, every author a work.
    const fn consistent(&self) -> bool {
        self.works <= self.views
            && self.authors <= self.works
            && (self.works == 0) == (self.authors == 0)
    }
}

/// A return-rate sample: `returned` of `size` person-days came back, from `people` distinct
/// people. For one day's cohort `people == size`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CohortCell {
    pub people: u64,
    pub size: u64,
    pub returned: u64,
}

impl CohortCell {
    /// ANL-07 for this cell alone.
    pub const fn passes(&self) -> bool {
        self.people >= MIN_COHORT
    }

    const fn consistent(&self) -> bool {
        self.returned <= self.size
            && self.people <= self.size
            && (self.people == 0) == (self.size == 0)
    }
}

/// ANL-08: whether a search group may be shown.
pub const fn search_group_visible(requests: u64) -> bool {
    requests >= MIN_SEARCH_REQUESTS
}

/// What a partition may publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Disclosure<K> {
    /// The total and every group outside `hidden`.
    Groups { hidden: BTreeSet<K> },
    /// Only the total.
    TotalOnly,
    /// Nothing: the total itself is too small.
    Hidden,
}

impl<K: Ord> Disclosure<K> {
    pub fn total_visible(&self) -> bool {
        !matches!(self, Self::Hidden)
    }

    pub fn group_visible(&self, key: &K) -> bool {
        matches!(self, Self::Groups { hidden } if !hidden.contains(key))
    }
}

/// Input that no source produces. The caller reports the block as unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DisclosureError {
    #[error("analytics groups do not add up to their total")]
    Inconsistent,
    #[error("an analytics group appears twice")]
    DuplicateGroup,
    #[error("an analytics sum overflows")]
    Overflow,
}

fn checked_sum(values: impl IntoIterator<Item = u64>) -> Result<u64, DisclosureError> {
    values
        .into_iter()
        .try_fold(0u64, u64::checked_add)
        .ok_or(DisclosureError::Overflow)
}

fn unique<K: Ord, C>(groups: &[(K, C)]) -> Result<(), DisclosureError> {
    let mut seen = BTreeSet::new();
    groups
        .iter()
        .all(|(key, _)| seen.insert(key))
        .then_some(())
        .ok_or(DisclosureError::DuplicateGroup)
}

/// Grow the hidden set from the primary failures until `safe` accepts it.
fn complement<K: Ord + Clone, C: Copy>(
    groups: &[(K, C)],
    value: impl Fn(&C) -> u64,
    passes: impl Fn(&C) -> bool,
    safe: impl Fn(&[C]) -> bool,
) -> Disclosure<K> {
    let mut hidden: Vec<bool> = groups.iter().map(|(_, cell)| !passes(cell)).collect();
    if !hidden.contains(&true) {
        return Disclosure::Groups {
            hidden: BTreeSet::new(),
        };
    }
    loop {
        let remainder: Vec<C> = groups
            .iter()
            .zip(&hidden)
            .filter_map(|((_, cell), hide)| hide.then_some(*cell))
            .collect();
        if safe(&remainder) {
            break;
        }
        let next = groups
            .iter()
            .enumerate()
            .filter(|(index, _)| !hidden[*index])
            .min_by(|(_, (ka, a)), (_, (kb, b))| value(a).cmp(&value(b)).then_with(|| ka.cmp(kb)));
        match next {
            Some((index, _)) => hidden[index] = true,
            None => return Disclosure::TotalOnly,
        }
    }
    if hidden.iter().all(|hide| *hide) {
        return Disclosure::TotalOnly;
    }
    Disclosure::Groups {
        hidden: groups
            .iter()
            .zip(&hidden)
            .filter(|(_, hide)| **hide)
            .map(|((key, _), _)| key.clone())
            .collect(),
    }
}

/// ANL-03 for a views partition: `total` with its own distinct works and authors, and groups
/// whose views add up to it.
pub fn disclose_views<K: Ord + Clone>(
    total: ViewsCell,
    groups: &[(K, ViewsCell)],
) -> Result<Disclosure<K>, DisclosureError> {
    unique(groups)?;
    let parts_fit = groups.iter().all(|(_, cell)| {
        cell.consistent() && cell.works <= total.works && cell.authors <= total.authors
    });
    let single_is_total = groups.len() != 1 || groups[0].1 == total;
    if !total.consistent()
        || !parts_fit
        || !single_is_total
        || (!groups.is_empty() && checked_sum(groups.iter().map(|(_, c)| c.views))? != total.views)
    {
        return Err(DisclosureError::Inconsistent);
    }
    if !total.passes() {
        return Ok(Disclosure::Hidden);
    }
    Ok(complement(
        groups,
        |cell| cell.views,
        ViewsCell::passes,
        |remainder| {
            remainder.len() >= 2
                && remainder.iter().any(|cell| cell.views > 0)
                && remainder.iter().any(|cell| cell.works >= MIN_WORKS)
                && remainder.iter().any(|cell| cell.authors >= MIN_AUTHORS)
        },
    ))
}

/// The works that fall in one `class` of a published partition and carry exactly the overlapping
/// cells `cells`, with their views and lower bounds of their distinct works and authors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atom<C, K> {
    pub class: C,
    pub cells: BTreeSet<K>,
    pub views: ViewsCell,
}

/// ANL-03 for overlapping cells (root themes) published beside `total` and a partition of it.
/// `atoms` partition the total's views; the class of an atom is the partition group it belongs to
/// when that group is visible, or one shared class for the hidden rest. Returns the cells that may
/// be shown (see the module documentation); none when the total itself is hidden.
pub fn disclose_overlapping<C: Ord + Clone, K: Ord + Clone>(
    total: ViewsCell,
    cells: &[(K, ViewsCell)],
    atoms: &[Atom<C, K>],
) -> Result<BTreeSet<K>, DisclosureError> {
    unique(cells)?;
    let known: BTreeSet<&K> = cells.iter().map(|(key, _)| key).collect();
    let cells_fit = cells.iter().all(|(_, cell)| {
        cell.consistent() && cell.works <= total.works && cell.authors <= total.authors
    });
    let atoms_fit = atoms.iter().all(|atom| {
        atom.views.consistent()
            && atom.views.views > 0
            && atom.cells.iter().all(|key| known.contains(key))
    });
    if !total.consistent() || !cells_fit || !atoms_fit {
        return Err(DisclosureError::Inconsistent);
    }
    if checked_sum(atoms.iter().map(|atom| atom.views.views))? != total.views {
        return Err(DisclosureError::Inconsistent);
    }
    for (key, cell) in cells {
        let covered = checked_sum(
            atoms
                .iter()
                .filter(|atom| atom.cells.contains(key))
                .map(|atom| atom.views.views),
        )?;
        if covered != cell.views {
            return Err(DisclosureError::Inconsistent);
        }
    }
    if !total.passes() {
        return Ok(BTreeSet::new());
    }
    let mut shown: Vec<&(K, ViewsCell)> = cells.iter().filter(|(_, cell)| cell.passes()).collect();
    loop {
        if shown.is_empty() || atoms_pass(atoms, &shown)? {
            return Ok(shown.into_iter().map(|(key, _)| key.clone()).collect());
        }
        let smallest = shown
            .iter()
            .enumerate()
            .min_by(|(_, (ka, a)), (_, (kb, b))| a.views.cmp(&b.views).then_with(|| ka.cmp(kb)))
            .map(|(index, _)| index);
        if let Some(index) = smallest {
            shown.remove(index);
        }
    }
}

/// Whether every atom of the coarsening by the `shown` cells passes the threshold.
fn atoms_pass<C: Ord + Clone, K: Ord + Clone>(
    atoms: &[Atom<C, K>],
    shown: &[&(K, ViewsCell)],
) -> Result<bool, DisclosureError> {
    let mut coarse: std::collections::BTreeMap<(C, Vec<&K>), ViewsCell> =
        std::collections::BTreeMap::new();
    for atom in atoms {
        let keys: Vec<&K> = shown
            .iter()
            .map(|(key, _)| key)
            .filter(|key| atom.cells.contains(*key))
            .collect();
        let cell = coarse
            .entry((atom.class.clone(), keys))
            .or_insert(ViewsCell {
                views: 0,
                works: 0,
                authors: 0,
            });
        cell.views = cell
            .views
            .checked_add(atom.views.views)
            .ok_or(DisclosureError::Overflow)?;
        cell.works = cell
            .works
            .checked_add(atom.views.works)
            .ok_or(DisclosureError::Overflow)?;
        cell.authors = cell.authors.max(atom.views.authors);
    }
    Ok(coarse.values().all(ViewsCell::passes))
}

/// ANL-07 for a partition of return-rate samples (cohort days, or a short period inside a long
/// one). The hidden remainder must also be mixed (some but not all came back), or every hidden
/// sample's rate would follow from it.
pub fn disclose_cohorts<K: Ord + Clone>(
    total: CohortCell,
    groups: &[(K, CohortCell)],
) -> Result<Disclosure<K>, DisclosureError> {
    unique(groups)?;
    let parts_fit = groups
        .iter()
        .all(|(_, cell)| cell.consistent() && cell.people <= total.people);
    let single_is_total = groups.len() != 1 || groups[0].1 == total;
    let sums_match = groups.is_empty()
        || (checked_sum(groups.iter().map(|(_, c)| c.size))? == total.size
            && checked_sum(groups.iter().map(|(_, c)| c.returned))? == total.returned);
    if !total.consistent() || !parts_fit || !single_is_total || !sums_match {
        return Err(DisclosureError::Inconsistent);
    }
    if !total.passes() {
        return Ok(Disclosure::Hidden);
    }
    Ok(complement(
        groups,
        |cell| cell.size,
        CohortCell::passes,
        |remainder| {
            // Bounded by the total's sums, which were checked above.
            let size: u64 = remainder.iter().map(|cell| cell.size).sum();
            let returned: u64 = remainder.iter().map(|cell| cell.returned).sum();
            remainder.len() >= 2
                && 0 < returned
                && returned < size
                && remainder.iter().any(|cell| cell.people >= MIN_COHORT)
        },
    ))
}
