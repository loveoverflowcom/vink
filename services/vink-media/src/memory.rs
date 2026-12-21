//! Thread-safe in-memory [`MediaStore`] adapter for tests and contract verification.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::RwLock;

use crate::domain::{
    ContentDigest, DeleteOutcome, MediaStore, ObjectKey, ObjectReceipt, StoreError,
};

/// In-memory [`MediaStore`] implementing the exact same immutability, error taxonomy,
/// and idempotent delete semantics as [`crate::LocalFsStore`].
#[derive(Debug, Default)]
pub struct MemoryMediaStore {
    objects: RwLock<BTreeMap<ObjectKey, Vec<u8>>>,
    unavailable: RwLock<Option<String>>,
}

impl MemoryMediaStore {
    /// Creates an empty healthy in-memory store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Simulates a store outage (`Some(reason)`) or restores normal operation (`None`).
    ///
    /// While unavailable, `put_new`, `read`, and `delete` return [`StoreError::Unavailable`]
    /// instead of [`StoreError::NotFound`] or [`DeleteOutcome::AlreadyAbsent`].
    pub fn set_unavailable(&self, reason: Option<String>) {
        if let Ok(mut guard) = self.unavailable.write() {
            *guard = reason;
        }
    }

    /// Returns the number of currently stored objects.
    #[must_use]
    pub fn len(&self) -> usize {
        self.objects.read().map(|map| map.len()).unwrap_or(0)
    }

    /// Returns `true` when no objects are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Replaces raw bytes for an existing key only for corruption/tamper testing.
    #[cfg(test)]
    pub(crate) fn corrupt_bytes_for_test(&self, key: &ObjectKey, bytes: Vec<u8>) {
        let mut map = self.objects.write().expect("memory store lock");
        map.insert(*key, bytes);
    }

    fn check_available(&self) -> Result<(), StoreError> {
        let guard = self
            .unavailable
            .read()
            .map_err(|_| StoreError::Unavailable {
                detail: "memory store availability lock poisoned".into(),
            })?;
        if let Some(detail) = guard.as_ref() {
            return Err(StoreError::Unavailable {
                detail: detail.clone(),
            });
        }
        Ok(())
    }
}

impl MediaStore for MemoryMediaStore {
    fn put_new(&self, key: &ObjectKey, bytes: &[u8]) -> Result<ObjectReceipt, StoreError> {
        self.check_available()?;
        let mut map = self.objects.write().map_err(|_| StoreError::Unavailable {
            detail: "memory store lock poisoned".into(),
        })?;
        match map.entry(*key) {
            Entry::Occupied(_) => Err(StoreError::AlreadyExists { key: *key }),
            Entry::Vacant(slot) => {
                let digest = ContentDigest::of_bytes(bytes);
                slot.insert(bytes.to_vec());
                Ok(ObjectReceipt {
                    key: *key,
                    bytes: bytes.len() as u64,
                    digest,
                })
            }
        }
    }

    fn read(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError> {
        self.check_available()?;
        let map = self.objects.read().map_err(|_| StoreError::Unavailable {
            detail: "memory store lock poisoned".into(),
        })?;
        map.get(key)
            .cloned()
            .ok_or(StoreError::NotFound { key: *key })
    }

    fn delete(&self, key: &ObjectKey) -> Result<DeleteOutcome, StoreError> {
        self.check_available()?;
        let mut map = self.objects.write().map_err(|_| StoreError::Unavailable {
            detail: "memory store lock poisoned".into(),
        })?;
        if map.remove(key).is_some() {
            Ok(DeleteOutcome::Deleted)
        } else {
            Ok(DeleteOutcome::AlreadyAbsent)
        }
    }
}
