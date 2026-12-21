//! Object-level migration verification and rollback routing across [`MediaStore`] backends.
//!
//! Copying objects between stores and rolling back write traffic preserve the exact
//! [`ObjectKey`] so Markdown references (`vink-media:<id>`) never need to be rewritten.

use std::fmt;
use std::sync::RwLock;

use crate::domain::{
    ContentDigest, DeleteOutcome, MediaStore, ObjectKey, ObjectReceipt, StoreError,
};

/// Result of verifying and copying one object to a destination store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MigrationReceipt {
    /// Preserved key shared by source and destination stores.
    pub key: ObjectKey,
    /// Verified byte count.
    pub bytes: u64,
    /// Verified SHA-256 digest.
    pub digest: ContentDigest,
    /// Whether the destination received a fresh copy or already held verified identical bytes.
    pub destination_state: DestinationState,
}

/// How the destination store satisfied a verified migration step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinationState {
    /// Written via `put_new` and re-read from the destination with matching size and digest.
    Copied,
    /// Already existed at the destination and re-read matched the expected size and digest.
    AlreadyPresentVerified,
}

/// Failure during verified single-object migration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MigrationError {
    /// Reading the object from the source store failed.
    SourceRead(StoreError),
    /// Writing the object to the destination store failed.
    DestinationWrite(StoreError),
    /// Re-reading the object from the destination store for verification failed.
    DestinationRead(StoreError),
    /// Source or destination bytes did not match the expected byte length.
    SizeMismatch {
        location: &'static str,
        expected: u64,
        actual: u64,
    },
    /// Source or destination bytes did not match the expected SHA-256 digest.
    DigestMismatch {
        location: &'static str,
        expected: ContentDigest,
        actual: ContentDigest,
    },
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceRead(err) => write!(f, "migration source read failed: {err}"),
            Self::DestinationWrite(err) => write!(f, "migration destination write failed: {err}"),
            Self::DestinationRead(err) => write!(f, "migration destination read failed: {err}"),
            Self::SizeMismatch {
                location,
                expected,
                actual,
            } => write!(
                f,
                "migration {location} size mismatch: expected {expected} bytes, got {actual}"
            ),
            Self::DigestMismatch {
                location,
                expected,
                actual,
            } => write!(
                f,
                "migration {location} digest mismatch: expected {expected}, got {actual}"
            ),
        }
    }
}

impl std::error::Error for MigrationError {}

/// Copies one immutable object from `source` to `destination` under the same [`ObjectKey`],
/// checking byte length and SHA-256 [`ContentDigest`] on both source and destination re-read.
///
/// If the destination already contains `key`, this function re-reads the destination and
/// succeeds with [`DestinationState::AlreadyPresentVerified`] only when the stored bytes
/// match `expected_bytes` and `expected_digest`.
pub fn copy_and_verify_object(
    source: &dyn MediaStore,
    destination: &dyn MediaStore,
    key: &ObjectKey,
    expected_digest: &ContentDigest,
    expected_bytes: u64,
) -> Result<MigrationReceipt, MigrationError> {
    let source_bytes = source.read(key).map_err(MigrationError::SourceRead)?;
    verify_payload("source", &source_bytes, expected_digest, expected_bytes)?;

    let destination_state = match destination.put_new(key, &source_bytes) {
        Ok(receipt) => {
            if receipt.bytes != expected_bytes {
                return Err(MigrationError::SizeMismatch {
                    location: "destination receipt",
                    expected: expected_bytes,
                    actual: receipt.bytes,
                });
            }
            if receipt.digest != *expected_digest {
                return Err(MigrationError::DigestMismatch {
                    location: "destination receipt",
                    expected: *expected_digest,
                    actual: receipt.digest,
                });
            }
            DestinationState::Copied
        }
        Err(StoreError::AlreadyExists { .. }) => DestinationState::AlreadyPresentVerified,
        Err(err) => return Err(MigrationError::DestinationWrite(err)),
    };

    let dest_bytes = destination
        .read(key)
        .map_err(MigrationError::DestinationRead)?;
    verify_payload("destination", &dest_bytes, expected_digest, expected_bytes)?;

    Ok(MigrationReceipt {
        key: *key,
        bytes: expected_bytes,
        digest: *expected_digest,
        destination_state,
    })
}

fn verify_payload(
    location: &'static str,
    bytes: &[u8],
    expected_digest: &ContentDigest,
    expected_bytes: u64,
) -> Result<(), MigrationError> {
    let actual_len = bytes.len() as u64;
    if actual_len != expected_bytes {
        return Err(MigrationError::SizeMismatch {
            location,
            expected: expected_bytes,
            actual: actual_len,
        });
    }
    let actual_digest = ContentDigest::of_bytes(bytes);
    if actual_digest != *expected_digest {
        return Err(MigrationError::DigestMismatch {
            location,
            expected: *expected_digest,
            actual: actual_digest,
        });
    }
    Ok(())
}

/// Which backing store receives new writes in a [`FallbackMediaStore`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveStore {
    Primary,
    Secondary,
}

/// Dual-backend adapter for cutover and rollback without modifying Markdown or [`ObjectKey`]s.
///
/// - `put_new` requires a confirmed miss on the inactive store before writing to the active one.
///   Changes of target wait for in-flight puts on this router. Across processes the App must
///   coordinate a single write target and fence migration against deletion.
/// - `read` checks the active target first and falls back to the other store **only** on
///   [`StoreError::NotFound`] (never hiding [`StoreError::Unavailable`] or [`StoreError::UnsafePath`]).
/// - `delete` removes the key from **both** stores so revocation holds across cutover and rollback.
pub struct FallbackMediaStore<P, S> {
    primary: P,
    secondary: S,
    write_target: RwLock<ActiveStore>,
}

impl<P, S> FallbackMediaStore<P, S> {
    /// Creates a dual store starting with `initial_write_target`.
    #[must_use]
    pub fn new(primary: P, secondary: S, initial_write_target: ActiveStore) -> Self {
        Self {
            primary,
            secondary,
            write_target: RwLock::new(initial_write_target),
        }
    }

    /// Switches which store receives new `put_new` calls (e.g. cutover or rollback).
    pub fn set_write_target(&self, target: ActiveStore) {
        *self.write_target.write().unwrap_or_else(|e| e.into_inner()) = target;
    }

    /// Returns the store currently receiving new `put_new` calls.
    #[must_use]
    pub fn write_target(&self) -> ActiveStore {
        *self.write_target.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Borrows the primary store.
    #[must_use]
    pub const fn primary(&self) -> &P {
        &self.primary
    }

    /// Borrows the secondary store.
    #[must_use]
    pub const fn secondary(&self) -> &S {
        &self.secondary
    }
}

impl<P: MediaStore, S: MediaStore> MediaStore for FallbackMediaStore<P, S> {
    fn put_new(&self, key: &ObjectKey, bytes: &[u8]) -> Result<ObjectReceipt, StoreError> {
        let target = self.write_target.read().unwrap_or_else(|e| e.into_inner());
        let (active, inactive): (&dyn MediaStore, &dyn MediaStore) = match *target {
            ActiveStore::Primary => (&self.primary, &self.secondary),
            ActiveStore::Secondary => (&self.secondary, &self.primary),
        };
        match inactive.read(key) {
            Ok(_) => Err(StoreError::AlreadyExists { key: *key }),
            Err(StoreError::NotFound { .. }) => active.put_new(key, bytes),
            Err(err) => Err(err),
        }
    }

    fn read(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError> {
        let (first, second): (&dyn MediaStore, &dyn MediaStore) = match self.write_target() {
            ActiveStore::Primary => (&self.primary, &self.secondary),
            ActiveStore::Secondary => (&self.secondary, &self.primary),
        };
        match first.read(key) {
            Ok(bytes) => Ok(bytes),
            Err(StoreError::NotFound { .. }) => second.read(key),
            Err(err) => Err(err),
        }
    }

    fn delete(&self, key: &ObjectKey) -> Result<DeleteOutcome, StoreError> {
        // Attempt both even if one fails. An error still requires a retry by the caller.
        let primary = self.primary.delete(key);
        let secondary = self.secondary.delete(key);
        let outcomes = [primary?, secondary?];
        if outcomes.contains(&DeleteOutcome::Deleted) {
            Ok(DeleteOutcome::Deleted)
        } else {
            Ok(DeleteOutcome::AlreadyAbsent)
        }
    }
}
