//! Ranked tables (ANL-05; ANL-M-07 and ANL-M-08 in the dictionary).
//!
//! A table has one unit. Rows are ordered by value, highest first; equal values are ordered by
//! key, ascending, so two reads of the same facts give the same table. A zero value never ranks.
//! Which works are eligible (current publication, lifecycle) is the caller's input; this rule
//! only orders and cuts.
//!
//! **Candidates (#1032).** The job keeps the [`TOP_CANDIDATES`] highest works of a pass; a read
//! drops the candidates that are no longer eligible and ranks the rest. Every work outside the
//! list ranks below every candidate at the pass, so the read's table is the exact top of the
//! pass's values when the list held every work that had a value, or when at least [`TOP_ROWS`]
//! candidates survive ([`exact`]). Otherwise rows may be missing until the next pass.

use std::collections::BTreeSet;

/// Rows shown per table.
pub const TOP_ROWS: usize = 10;

/// Candidates the job keeps per table (K, dictionary ANL-M-07).
pub const TOP_CANDIDATES: usize = 50;

/// Whether a table ranked from `survivors` of `stored` candidates is the exact top of the pass's
/// values: the job stored fewer than [`TOP_CANDIDATES`] (it kept every work with a value), or
/// enough survivors remain to fill [`TOP_ROWS`].
pub const fn exact(stored: usize, survivors: usize) -> bool {
    stored < TOP_CANDIDATES || survivors >= TOP_ROWS
}

/// The unit of a ranked table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TopUnit {
    /// Thấm on the current public revision.
    Endorsements,
    /// Public root comments and replies.
    PublicComments,
}

/// One row: 1-based rank, key and value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopRow<K> {
    pub rank: usize,
    pub key: K,
    pub value: u64,
}

/// A ranked table of one unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopTable<K> {
    unit: TopUnit,
    rows: Vec<TopRow<K>>,
}

impl<K> TopTable<K> {
    pub const fn unit(&self) -> TopUnit {
        self.unit
    }

    pub fn rows(&self) -> &[TopRow<K>] {
        &self.rows
    }
}

/// The same key was given twice: the caller's aggregation is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a ranked key appears twice")]
pub struct DuplicateKey;

/// Rank `candidates` and keep the first `limit` rows with a value above zero.
pub fn rank<K: Ord + Copy>(
    unit: TopUnit,
    candidates: impl IntoIterator<Item = (K, u64)>,
    limit: usize,
) -> Result<TopTable<K>, DuplicateKey> {
    let mut items: Vec<(K, u64)> = candidates.into_iter().collect();
    let mut seen = BTreeSet::new();
    if !items.iter().all(|(key, _)| seen.insert(*key)) {
        return Err(DuplicateKey);
    }
    items.retain(|(_, value)| *value > 0);
    items.sort_by(|(ka, a), (kb, b)| b.cmp(a).then_with(|| ka.cmp(kb)));
    let rows = items
        .into_iter()
        .take(limit)
        .enumerate()
        .map(|(index, (key, value))| TopRow {
            rank: index + 1,
            key,
            value,
        })
        .collect();
    Ok(TopTable { unit, rows })
}
