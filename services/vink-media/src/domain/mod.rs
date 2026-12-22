//! Pure domain types and storage port for `vink-media`.
//!
//! This module contains no filesystem, HTTP, database, UI, or runtime dependencies.
//! Callers work exclusively with server-generated [`ObjectKey`] values and
//! [`ContentDigest`] receipts without knowing physical paths or storage backends.

use std::fmt;
use std::str::FromStr;

use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Opaque, immutable, server-generated identifier for a stored media object.
///
/// An `ObjectKey` is strictly a canonical lowercase hyphenated UUID (36 ASCII characters),
/// decoupled from client filenames, URLs, path separators, and file extensions.
///
/// Direct construction from an arbitrary string is prevented by a private field:
///
/// ```compile_fail
/// use vink_media::ObjectKey;
///
/// let _ = ObjectKey("../etc/passwd".to_string());
/// ```
///
/// Lawful twin: construct keys via [`ObjectKey::generate`] or fallible [`ObjectKey::parse`]:
///
/// ```
/// use vink_media::ObjectKey;
///
/// let generated = ObjectKey::generate();
/// let parsed = ObjectKey::parse(generated.as_str()).expect("canonical key parses");
/// assert_eq!(generated, parsed);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectKey {
    uuid: Uuid,
    canonical: [u8; 36],
}

impl ObjectKey {
    /// Generates a new server-owned UUIDv7 object key.
    #[must_use]
    pub fn generate() -> Self {
        Self::from_uuid(Uuid::now_v7())
    }

    /// Builds an [`ObjectKey`] from an already validated [`Uuid`].
    #[must_use]
    pub fn from_uuid(uuid: Uuid) -> Self {
        let mut canonical = [0u8; 36];
        let encoded = uuid.hyphenated().encode_lower(&mut canonical);
        debug_assert_eq!(encoded.len(), 36);
        Self { uuid, canonical }
    }

    /// Parses a strictly canonical lowercase hyphenated UUID string.
    ///
    /// Rejects filenames, extensions, URLs, path traversal (`..`, `/`, `\`),
    /// whitespace, uppercase variants, and NUL bytes.
    pub fn parse(raw: &str) -> Result<Self, ObjectKeyError> {
        if raw.len() != 36 || !raw.is_ascii() {
            return Err(ObjectKeyError::InvalidFormat);
        }
        if !raw
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-'))
        {
            return Err(ObjectKeyError::InvalidFormat);
        }
        let uuid = Uuid::parse_str(raw).map_err(|_| ObjectKeyError::InvalidFormat)?;
        let key = Self::from_uuid(uuid);
        if key.as_str() != raw {
            return Err(ObjectKeyError::InvalidFormat);
        }
        Ok(key)
    }

    /// Returns the canonical 36-byte lowercase ASCII representation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // SAFETY-free: `canonical` is always encoded from lowercase ASCII hex and '-'.
        std::str::from_utf8(&self.canonical).expect("UUID hyphenated encoding is valid ASCII")
    }

    /// Returns the underlying [`Uuid`].
    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.uuid
    }

    /// Returns two deterministic 2-character lowercase hex shard labels derived from
    /// the random trailing bytes of the UUID (avoiding UUIDv7 timestamp hot-sharding).
    #[must_use]
    pub fn shard_segments(&self) -> (&str, &str) {
        let s = self.as_str();
        // Canonical layout: 8-4-4-4-12 => indices 24..36 are the final 6 random bytes.
        // Bytes 14..16 correspond to characters 32..34 and 34..36.
        (&s[32..34], &s[34..36])
    }
}

impl fmt::Debug for ObjectKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ObjectKey").field(&self.as_str()).finish()
    }
}

impl fmt::Display for ObjectKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ObjectKey {
    type Err = ObjectKeyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// Error returned when parsing an invalid [`ObjectKey`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKeyError {
    /// The input is not a canonical lowercase hyphenated UUID.
    InvalidFormat,
}

impl fmt::Display for ObjectKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFormat => {
                f.write_str("object key must be a canonical lowercase hyphenated UUID")
            }
        }
    }
}

impl std::error::Error for ObjectKeyError {}

/// SHA-256 digest of an immutable media object's exact stored bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContentDigest([u8; 32]);

impl ContentDigest {
    /// Computes the SHA-256 digest of `bytes`.
    #[must_use]
    pub fn of_bytes(bytes: &[u8]) -> Self {
        let hash = Sha256::digest(bytes);
        let mut out = [0u8; 32];
        out.copy_from_slice(&hash);
        Self(out)
    }

    /// Parses a 64-character lowercase hexadecimal SHA-256 digest.
    pub fn parse_hex(raw: &str) -> Result<Self, DigestError> {
        if raw.len() != 64 || !raw.is_ascii() {
            return Err(DigestError::InvalidHex);
        }
        let mut out = [0u8; 32];
        let bytes = raw.as_bytes();
        for (i, slot) in out.iter_mut().enumerate() {
            let hi = decode_lower_hex(bytes[i * 2])?;
            let lo = decode_lower_hex(bytes[i * 2 + 1])?;
            *slot = (hi << 4) | lo;
        }
        Ok(Self(out))
    }

    /// Returns the raw 32-byte digest.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Encodes the digest as 64 lowercase hexadecimal characters.
    #[must_use]
    pub fn to_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for &byte in &self.0 {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
        out
    }
}

fn decode_lower_hex(b: u8) -> Result<u8, DigestError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        _ => Err(DigestError::InvalidHex),
    }
}

impl fmt::Debug for ContentDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ContentDigest")
            .field(&self.to_hex())
            .finish()
    }
}

impl fmt::Display for ContentDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for ContentDigest {
    type Err = DigestError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_hex(s)
    }
}

/// Error returned when parsing an invalid [`ContentDigest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestError {
    /// The input is not 64 lowercase hexadecimal ASCII characters.
    InvalidHex,
}

impl fmt::Display for DigestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHex => f.write_str("content digest must be 64 lowercase hex characters"),
        }
    }
}

impl std::error::Error for DigestError {}

/// Verified receipt returned by [`MediaStore::put_new`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectReceipt {
    /// Immutable key assigned to the stored bytes.
    pub key: ObjectKey,
    /// Exact byte length committed to the store.
    pub bytes: u64,
    /// SHA-256 digest of the committed bytes.
    pub digest: ContentDigest,
}

/// Outcome of an idempotent [`MediaStore::delete`] call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteOutcome {
    /// The object existed and was removed.
    Deleted,
    /// The object was already absent; repeated deletes remain safe.
    AlreadyAbsent,
}

/// Closed error taxonomy for [`MediaStore`] operations.
///
/// Distinguishes missing objects (`NotFound`) from store/I/O failures (`Unavailable`),
/// capacity failures (`QuotaOrNoSpace`), immutability conflicts (`AlreadyExists`),
/// and path/symlink violations (`UnsafePath`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// An object already exists for `key`; `put_new` never overwrites.
    AlreadyExists { key: ObjectKey },
    /// No object exists for `key` in a healthy store.
    NotFound { key: ObjectKey },
    /// Path traversal, untrusted symlink, forbidden webroot overlap, or non-regular file detected.
    UnsafePath { detail: String },
    /// The backing volume or quota has insufficient space.
    QuotaOrNoSpace { detail: String },
    /// The store is unavailable, unmounted, unreadable, or failed during I/O.
    Unavailable { detail: String },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyExists { key } => write!(f, "media object already exists: {key}"),
            Self::NotFound { key } => write!(f, "media object not found: {key}"),
            Self::UnsafePath { detail } => write!(f, "unsafe media storage path: {detail}"),
            Self::QuotaOrNoSpace { detail } => write!(f, "media storage out of space: {detail}"),
            Self::Unavailable { detail } => write!(f, "media store unavailable: {detail}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Storage backend contract for immutable media objects.
///
/// Implementations must guarantee:
/// - `put_new` never overwrites an existing key; concurrent writers racing on the same
///   key produce at most one winner and leave no partial object visible to `read`.
/// - `read` returns exact committed bytes and distinguishes [`StoreError::NotFound`] from
///   [`StoreError::Unavailable`] and [`StoreError::UnsafePath`].
/// - `delete` is idempotent: deleting an absent key returns `Ok(DeleteOutcome::AlreadyAbsent)`.
pub trait MediaStore: Send + Sync {
    /// Atomically publishes `bytes` under `key` if and only if `key` is unused.
    fn put_new(&self, key: &ObjectKey, bytes: &[u8]) -> Result<ObjectReceipt, StoreError>;

    /// Reads the complete committed bytes for `key`.
    fn read(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError>;

    /// The committed size of `key`, with the same errors as `read`. It proves presence, not content.
    fn size(&self, key: &ObjectKey) -> Result<u64, StoreError> {
        self.read(key).map(|bytes| bytes.len() as u64)
    }

    /// Deletes `key` if present; deleting an absent key is safe and idempotent.
    fn delete(&self, key: &ObjectKey) -> Result<DeleteOutcome, StoreError>;
}
