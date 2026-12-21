//! Immutable local filesystem [`MediaStore`] adapter.
//!
//! Implements `CHOICE-01` (same-volume staging + atomic non-overwriting `hard_link`):
//! 1. Write complete payload to `<root>/.staging/<nonce>.part` (`create_new`, `0o600`, `O_NOFOLLOW`).
//! 2. `sync_all()` the staging file before publication.
//! 3. Atomically publish to `<root>/objects/<s1>/<s2>/<key>` via [`std::fs::hard_link`],
//!    which fails with `AlreadyExists` if another writer won the race — never overwriting.
//! 4. `sync_all()` the parent shard directory and unlink the staging entry.
//! 5. On any failure or race loss, an RAII guard removes the staging file so readers never
//!    observe partial bytes.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

#[cfg(test)]
use std::sync::Mutex;

use uuid::Uuid;

use crate::domain::{
    ContentDigest, DeleteOutcome, MediaStore, ObjectKey, ObjectReceipt, StoreError,
};

const OBJECTS_DIR: &str = "objects";
const STAGING_DIR: &str = ".staging";
const WRITE_CHUNK_BYTES: usize = 64 * 1024;

/// Configuration for [`LocalFsStore`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFsConfig {
    root: PathBuf,
    forbidden_prefixes: Vec<PathBuf>,
}

impl LocalFsConfig {
    /// Creates a configuration targeting `root` (for example from `VINK_MEDIA_ROOT`).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            forbidden_prefixes: Vec::new(),
        }
    }

    /// Refuses opening the store if `root` equals, is inside, or contains `prefix`
    /// (such as `VINK_SITE_ROOT` / static webroot).
    #[must_use]
    pub fn with_forbidden_prefix(mut self, prefix: impl Into<PathBuf>) -> Self {
        self.forbidden_prefixes.push(prefix.into());
        self
    }

    /// Returns the configured store root path.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// Immutable local filesystem implementation of [`MediaStore`].
pub struct LocalFsStore {
    root: PathBuf,
    #[cfg(test)]
    fault: Mutex<Option<WriteFault>>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum WriteFault {
    /// Fail with an interrupted I/O error after writing `after_bytes` to the staging file.
    MidWriteInterrupted { after_bytes: usize },
    /// Fail with `StorageFull` (`ENOSPC` equivalent) after writing `after_bytes`.
    NoSpace { after_bytes: usize },
}

impl LocalFsStore {
    /// Opens or initializes a local media store at `config.root`.
    ///
    /// Rejects relative paths, `..` traversal components, symlink roots, and any overlap
    /// with configured forbidden prefixes (such as a static webroot).
    pub fn open(config: LocalFsConfig) -> Result<Self, StoreError> {
        validate_root_syntax(&config.root)?;
        check_forbidden_overlaps(&config.root, &config.forbidden_prefixes)?;

        ensure_real_dir(&config.root)?;
        // Re-check overlap against canonical paths once the directory exists.
        check_forbidden_overlaps(&config.root, &config.forbidden_prefixes)?;

        let objects = config.root.join(OBJECTS_DIR);
        let staging = config.root.join(STAGING_DIR);
        ensure_real_dir(&objects)?;
        ensure_real_dir(&staging)?;

        Ok(Self {
            root: config.root,
            #[cfg(test)]
            fault: Mutex::new(None),
        })
    }

    /// Removes orphaned `.part` staging files older than `max_age` without touching `objects/`.
    ///
    /// Intended for recovery after an abrupt process crash between staging creation and unlink.
    pub fn prune_staging_older_than(&self, max_age: Duration) -> Result<usize, StoreError> {
        self.verify_store_healthy()?;
        let staging = self.root.join(STAGING_DIR);
        verify_existing_real_dir(&staging, ".staging")?;
        let now = SystemTime::now();
        let mut removed = 0usize;
        let entries = fs::read_dir(&staging).map_err(|e| classify_io("read .staging", e))?;
        for entry in entries {
            let entry = entry.map_err(|e| classify_io("iterate .staging", e))?;
            let path = entry.path();
            let meta =
                fs::symlink_metadata(&path).map_err(|e| classify_io("stat staging entry", e))?;
            if meta.file_type().is_symlink() || !meta.is_file() {
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) != Some("part") {
                continue;
            }
            let modified = meta.modified().unwrap_or(now);
            let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
            if age >= max_age {
                match fs::remove_file(&path) {
                    Ok(()) => removed += 1,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(classify_io("remove stale staging file", e)),
                }
            }
        }
        Ok(removed)
    }

    #[cfg(test)]
    pub(crate) fn inject_next_write_fault(&self, fault: WriteFault) {
        *self.fault.lock().expect("fault lock") = Some(fault);
    }

    #[cfg(test)]
    fn take_write_fault(&self) -> Option<WriteFault> {
        self.fault.lock().expect("fault lock").take()
    }

    #[cfg(test)]
    pub(crate) fn object_path_for_test(&self, key: &ObjectKey) -> PathBuf {
        let (s1, s2) = key.shard_segments();
        self.root
            .join(OBJECTS_DIR)
            .join(s1)
            .join(s2)
            .join(key.as_str())
    }

    #[cfg(test)]
    pub(crate) fn staging_dir_for_test(&self) -> PathBuf {
        self.root.join(STAGING_DIR)
    }

    fn verify_store_healthy(&self) -> Result<(), StoreError> {
        verify_existing_real_dir(&self.root, "store root")?;
        verify_existing_real_dir(&self.root.join(OBJECTS_DIR), "objects directory")?;
        Ok(())
    }

    fn resolve_shard_dirs_for_write(
        &self,
        key: &ObjectKey,
    ) -> Result<(PathBuf, PathBuf), StoreError> {
        self.verify_store_healthy()?;
        verify_existing_real_dir(&self.root.join(STAGING_DIR), "staging directory")?;
        let (s1, s2) = key.shard_segments();
        let d1 = self.root.join(OBJECTS_DIR).join(s1);
        ensure_real_dir(&d1)?;
        let d2 = d1.join(s2);
        ensure_real_dir(&d2)?;
        let final_path = d2.join(key.as_str());
        // Reject a pre-planted symlink at the target before doing staging work.
        match fs::symlink_metadata(&final_path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(StoreError::UnsafePath {
                    detail: "object target is a symlink".into(),
                });
            }
            Ok(meta) if !meta.is_file() => {
                return Err(StoreError::UnsafePath {
                    detail: "object target is not a regular file".into(),
                });
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(classify_io("stat object target", e)),
        }
        Ok((d2, final_path))
    }

    fn resolve_existing_object_path(
        &self,
        key: &ObjectKey,
    ) -> Result<Option<(PathBuf, PathBuf)>, StoreError> {
        self.verify_store_healthy()?;
        let (s1, s2) = key.shard_segments();
        let d1 = self.root.join(OBJECTS_DIR).join(s1);
        if !check_optional_real_dir(&d1, "shard level 1")? {
            return Ok(None);
        }
        let d2 = d1.join(s2);
        if !check_optional_real_dir(&d2, "shard level 2")? {
            return Ok(None);
        }
        let final_path = d2.join(key.as_str());
        match fs::symlink_metadata(&final_path) {
            Ok(meta) if meta.file_type().is_symlink() => Err(StoreError::UnsafePath {
                detail: "object target is a symlink".into(),
            }),
            Ok(meta) if !meta.is_file() => Err(StoreError::UnsafePath {
                detail: "object target is not a regular file".into(),
            }),
            Ok(_) => Ok(Some((d2, final_path))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(classify_io("stat object target", e)),
        }
    }

    fn create_staging_file(&self) -> Result<(File, StagingGuard), StoreError> {
        let staging_dir = self.root.join(STAGING_DIR);
        let nonce = Uuid::now_v7();
        let tmp_path = staging_dir.join(format!("{nonce}.part"));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let file = opts
            .open(&tmp_path)
            .map_err(|e| classify_io("create staging file", e))?;
        Ok((file, StagingGuard::new(tmp_path)))
    }
}

impl MediaStore for LocalFsStore {
    fn put_new(&self, key: &ObjectKey, bytes: &[u8]) -> Result<ObjectReceipt, StoreError> {
        let (parent_dir, final_path) = self.resolve_shard_dirs_for_write(key)?;
        let digest = ContentDigest::of_bytes(bytes);

        let (mut file, mut guard) = self.create_staging_file()?;
        #[cfg(test)]
        let fault = self.take_write_fault();

        #[cfg(test)]
        let mut written = 0usize;
        for chunk in bytes.chunks(WRITE_CHUNK_BYTES) {
            #[cfg(test)]
            if let Some(active_fault) = fault {
                let threshold = match active_fault {
                    WriteFault::MidWriteInterrupted { after_bytes }
                    | WriteFault::NoSpace { after_bytes } => after_bytes,
                };
                if written >= threshold {
                    return Err(apply_write_fault(active_fault));
                }
                let remaining = threshold - written;
                if remaining < chunk.len() {
                    file.write_all(&chunk[..remaining])
                        .map_err(|e| classify_io("write staging bytes", e))?;
                    return Err(apply_write_fault(active_fault));
                }
            }
            file.write_all(chunk)
                .map_err(|e| classify_io("write staging bytes", e))?;
            #[cfg(test)]
            {
                written += chunk.len();
            }
        }

        #[cfg(test)]
        if let Some(active_fault) = fault {
            return Err(apply_write_fault(active_fault));
        }

        file.flush()
            .map_err(|e| classify_io("flush staging file", e))?;
        file.sync_all()
            .map_err(|e| classify_io("sync staging file", e))?;
        drop(file);

        // CHOICE-01: atomic non-overwriting publication on the same volume via hard_link.
        match fs::hard_link(guard.path(), &final_path) {
            Ok(()) => {
                sync_dir(&parent_dir)?;
                guard.cleanup_now();
                Ok(ObjectReceipt {
                    key: *key,
                    bytes: bytes.len() as u64,
                    digest,
                })
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                // Distinguish a symlink planted at the race window from a real existing object.
                if let Ok(meta) = fs::symlink_metadata(&final_path)
                    && (meta.file_type().is_symlink() || !meta.is_file())
                {
                    return Err(StoreError::UnsafePath {
                        detail: "object target is a symlink or non-regular file".into(),
                    });
                }
                Err(StoreError::AlreadyExists { key: *key })
            }
            Err(e) => Err(classify_io("publish object via hard_link", e)),
        }
    }

    fn read(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError> {
        let Some((_parent, final_path)) = self.resolve_existing_object_path(key)? else {
            return Err(StoreError::NotFound { key: *key });
        };
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(unix)]
        {
            opts.custom_flags(libc::O_NOFOLLOW);
        }
        let mut file = match opts.open(&final_path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(StoreError::NotFound { key: *key });
            }
            Err(e) => return Err(classify_io("open object for read", e)),
        };
        let meta = file
            .metadata()
            .map_err(|e| classify_io("stat opened object", e))?;
        if !meta.is_file() {
            return Err(StoreError::UnsafePath {
                detail: "opened object is not a regular file".into(),
            });
        }
        let mut buf = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
        file.read_to_end(&mut buf)
            .map_err(|e| classify_io("read object bytes", e))?;
        Ok(buf)
    }

    fn delete(&self, key: &ObjectKey) -> Result<DeleteOutcome, StoreError> {
        let Some((parent_dir, final_path)) = self.resolve_existing_object_path(key)? else {
            return Ok(DeleteOutcome::AlreadyAbsent);
        };
        match fs::remove_file(&final_path) {
            Ok(()) => {
                let _ = sync_dir(&parent_dir);
                Ok(DeleteOutcome::Deleted)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(DeleteOutcome::AlreadyAbsent),
            Err(e) => Err(classify_io("remove object", e)),
        }
    }
}

#[cfg(test)]
fn apply_write_fault(fault: WriteFault) -> StoreError {
    match fault {
        WriteFault::MidWriteInterrupted { .. } => classify_io(
            "injected mid-write interruption",
            io::Error::new(io::ErrorKind::Interrupted, "simulated mid-write crash"),
        ),
        WriteFault::NoSpace { .. } => classify_io(
            "injected disk full",
            io::Error::new(io::ErrorKind::StorageFull, "simulated ENOSPC"),
        ),
    }
}

struct StagingGuard {
    path: PathBuf,
    armed: bool,
}

impl StagingGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn cleanup_now(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
            self.armed = false;
        }
    }
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        self.cleanup_now();
    }
}

fn validate_root_syntax(root: &Path) -> Result<(), StoreError> {
    if root.as_os_str().is_empty() {
        return Err(StoreError::UnsafePath {
            detail: "store root path must not be empty".into(),
        });
    }
    if !root.is_absolute() {
        return Err(StoreError::UnsafePath {
            detail: "store root path must be absolute".into(),
        });
    }
    for component in root.components() {
        if matches!(component, Component::ParentDir) {
            return Err(StoreError::UnsafePath {
                detail: "store root path must not contain `..`".into(),
            });
        }
    }
    Ok(())
}

fn check_forbidden_overlaps(root: &Path, forbidden: &[PathBuf]) -> Result<(), StoreError> {
    let resolved_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    for prefix in forbidden {
        if prefix.as_os_str().is_empty() {
            continue;
        }
        let resolved_prefix = fs::canonicalize(prefix).unwrap_or_else(|_| prefix.clone());
        if resolved_root.starts_with(&resolved_prefix)
            || resolved_prefix.starts_with(&resolved_root)
        {
            return Err(StoreError::UnsafePath {
                detail: "media root overlaps a forbidden prefix (such as static webroot)".into(),
            });
        }
    }
    Ok(())
}

fn ensure_real_dir(path: &Path) -> Result<(), StoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(StoreError::UnsafePath {
                    detail: "expected real directory, found symlink or non-directory".into(),
                });
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let mut builder = DirBuilder::new();
            #[cfg(unix)]
            {
                builder.mode(0o700);
            }
            match builder.create(path) {
                Ok(()) => Ok(()),
                Err(create_err) if create_err.kind() == io::ErrorKind::AlreadyExists => {
                    verify_existing_real_dir(path, "created directory")
                }
                Err(create_err) => Err(classify_io("create directory", create_err)),
            }
        }
        Err(e) => Err(classify_io("stat directory", e)),
    }
}

fn verify_existing_real_dir(path: &Path, label: &str) -> Result<(), StoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(StoreError::UnsafePath {
                    detail: format!("{label} is a symlink or not a directory"),
                });
            }
            Ok(())
        }
        Err(e) => Err(StoreError::Unavailable {
            detail: format!("{label} inaccessible: {e}"),
        }),
    }
}

fn check_optional_real_dir(path: &Path, label: &str) -> Result<bool, StoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(StoreError::UnsafePath {
                    detail: format!("{label} is a symlink or not a directory"),
                });
            }
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(classify_io(label, e)),
    }
}

fn sync_dir(dir: &Path) -> Result<(), StoreError> {
    #[cfg(unix)]
    {
        let handle = File::open(dir).map_err(|e| classify_io("open directory for sync", e))?;
        handle
            .sync_all()
            .map_err(|e| classify_io("sync parent directory", e))?;
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
    Ok(())
}

fn classify_io(context: &str, err: io::Error) -> StoreError {
    if err.kind() == io::ErrorKind::StorageFull {
        return StoreError::QuotaOrNoSpace {
            detail: format!("{context}: {err}"),
        };
    }
    #[cfg(unix)]
    if let Some(code) = err.raw_os_error() {
        if code == libc::ENOSPC || code == libc::EDQUOT {
            return StoreError::QuotaOrNoSpace {
                detail: format!("{context}: {err}"),
            };
        }
        if code == libc::ELOOP {
            return StoreError::UnsafePath {
                detail: format!("{context}: symlink loop or O_NOFOLLOW rejected ({err})"),
            };
        }
    }
    StoreError::Unavailable {
        detail: format!("{context}: {err}"),
    }
}
