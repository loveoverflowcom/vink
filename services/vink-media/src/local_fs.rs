//! Unix store. Resolve each component relative to an open directory, never by
//! re-opening a checked path. Publish a synced staging file with linkat (no replace).

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

#[cfg(test)]
use std::sync::Mutex;

use rustix::fs::{
    AtFlags, Dir, FileType, Mode, OFlags, Stat, fstatvfs, linkat, mkdirat, openat, statat, unlinkat,
};
use rustix::io::Errno;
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

/// Free and total space of the volume that holds the store, as its unprivileged owner sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub total_inodes: u64,
    pub available_inodes: u64,
}

/// Every published object of a store, for an operator's comparison with the database.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    pub objects: Vec<ObjectKey>,
    /// Entries this store never writes. They are counted, never opened or removed.
    pub foreign: usize,
}

/// Immutable local filesystem implementation of [`MediaStore`].
pub struct LocalFsStore {
    root: PathBuf,
    identity: (u64, u64),
    #[cfg(test)]
    fault: Mutex<Option<WriteFault>>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum WriteFault {
    MidWriteInterrupted { after_bytes: usize },
    NoSpace { after_bytes: usize },
    FileSync,
    DirectorySync,
}

impl LocalFsStore {
    /// Opens a private root or creates it under an existing, trusted parent.
    /// Neither media paths nor configured webroots may contain symlinks.
    pub fn open(config: LocalFsConfig) -> Result<Self, StoreError> {
        Self::open_with(config, true)
    }

    /// Opens a store that must already exist and creates nothing. A volume that is not mounted is
    /// then an error, not an empty store whose objects all look missing.
    pub fn open_existing(config: LocalFsConfig) -> Result<Self, StoreError> {
        Self::open_with(config, false)
    }

    fn open_with(config: LocalFsConfig, create: bool) -> Result<Self, StoreError> {
        let root = config.root;
        validate_layout(&root, &config.forbidden_prefixes)?;
        let dir = open_root(&root, create)?;
        validate_layout(&root, &config.forbidden_prefixes)?;
        for name in [OBJECTS_DIR, STAGING_DIR] {
            if create {
                ensure_dir(&dir, OsStr::new(name))?;
            } else {
                required_dir(&dir, OsStr::new(name))?;
            }
        }
        Ok(Self {
            root,
            identity: identity(&dir)?,
            #[cfg(test)]
            fault: Mutex::new(None),
        })
    }

    fn directories(&self) -> Result<(File, File), StoreError> {
        let root = open_root(&self.root, false)?;
        if identity(&root)? != self.identity {
            return Err(StoreError::Unavailable {
                detail: "store root replaced".into(),
            });
        }
        let objects = required_dir(&root, OsStr::new(OBJECTS_DIR))?;
        Ok((root, objects))
    }

    /// Removes old regular .part files only from the opened staging directory.
    pub fn prune_staging_older_than(&self, max_age: Duration) -> Result<usize, StoreError> {
        self.sweep_staging(max_age, true)
    }

    /// Counts the files [`Self::prune_staging_older_than`] would remove, and removes none.
    pub fn count_staging_older_than(&self, max_age: Duration) -> Result<usize, StoreError> {
        self.sweep_staging(max_age, false)
    }

    fn sweep_staging(&self, max_age: Duration, remove: bool) -> Result<usize, StoreError> {
        let (root, _) = self.directories()?;
        let staging = required_dir(&root, OsStr::new(STAGING_DIR))?;
        let entries = Dir::read_from(&staging).map_err(io_error("read staging"))?;
        let now = SystemTime::now();
        let mut found = 0;
        for entry in entries {
            let entry = entry.map_err(io_error("iterate staging"))?;
            let name = entry.file_name();
            if !name.to_bytes().ends_with(b".part") {
                continue;
            }
            let stat = match statat(&staging, name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => stat,
                Err(Errno::NOENT) => continue, // concurrent writer cleanup
                Err(e) => return Err(io_error("stat staging entry")(e)),
            };
            if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
                continue;
            }
            let modified = SystemTime::UNIX_EPOCH
                + Duration::new(stat.st_mtime.max(0) as u64, stat.st_mtime_nsec as u32);
            if now.duration_since(modified).is_ok_and(|age| age >= max_age) {
                if remove {
                    match unlinkat(&staging, name, AtFlags::empty()) {
                        Ok(()) => {}
                        Err(Errno::NOENT) => continue,
                        Err(e) => return Err(io_error("remove staging entry")(e)),
                    }
                }
                found += 1;
            }
        }
        Ok(found)
    }

    /// Space left on the volume, for monitoring.
    pub fn capacity(&self) -> Result<Capacity, StoreError> {
        let (root, _) = self.directories()?;
        let stat = fstatvfs(&root).map_err(io_error("read volume capacity"))?;
        Ok(Capacity {
            total_bytes: stat.f_blocks.saturating_mul(stat.f_frsize),
            available_bytes: stat.f_bavail.saturating_mul(stat.f_frsize),
            total_inodes: stat.f_files,
            available_inodes: stat.f_favail,
        })
    }

    /// Lists every published object. An object written during the walk may be absent.
    pub fn inventory(&self) -> Result<Inventory, StoreError> {
        let (_, objects) = self.directories()?;
        let mut found = Inventory::default();
        for first in names(&objects)? {
            let Some(first) = shard_dir(&objects, &first, &mut found)? else {
                continue;
            };
            for second in names(&first)? {
                let Some(shard) = shard_dir(&first, &second, &mut found)? else {
                    continue;
                };
                for name in names(&shard)? {
                    match name.to_str().and_then(|raw| ObjectKey::parse(raw).ok()) {
                        Some(key) if object_exists(&shard, &key)? => found.objects.push(key),
                        Some(_) => {} // deleted during the walk
                        None => found.foreign += 1,
                    }
                }
            }
        }
        Ok(found)
    }

    #[cfg(test)]
    pub(crate) fn inject_next_write_fault(&self, fault: WriteFault) {
        *self.fault.lock().expect("fault lock") = Some(fault);
    }

    #[cfg(test)]
    fn take_write_fault(&self) -> Option<WriteFault> {
        self.fault
            .lock()
            .expect("fault lock")
            .take_if(|f| !matches!(f, WriteFault::DirectorySync))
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

    fn existing_shard(&self, key: &ObjectKey) -> Result<Option<File>, StoreError> {
        let (_, objects) = self.directories()?;
        let (s1, s2) = key.shard_segments();
        let Some(first) = private_dir(&objects, OsStr::new(s1))? else {
            return Ok(None);
        };
        private_dir(&first, OsStr::new(s2))
    }

    fn sync_shard(&self, dir: &File) -> Result<(), StoreError> {
        #[cfg(test)]
        if matches!(
            self.fault.lock().expect("fault lock").take(),
            Some(WriteFault::DirectorySync)
        ) {
            return Err(classify_io("sync shard", io::ErrorKind::Other.into()));
        }
        sync_dir(dir)
    }
}

impl MediaStore for LocalFsStore {
    fn put_new(&self, key: &ObjectKey, bytes: &[u8]) -> Result<ObjectReceipt, StoreError> {
        let (root, objects) = self.directories()?;
        let staging = required_dir(&root, OsStr::new(STAGING_DIR))?;
        let (s1, s2) = key.shard_segments();
        let first = ensure_dir(&objects, OsStr::new(s1))?;
        let shard = ensure_dir(&first, OsStr::new(s2))?;
        if object_exists(&shard, key)? {
            // An earlier attempt may have published this entry and failed before syncing it. A
            // caller that finds its own bytes here will confirm them, so they must be durable.
            self.sync_shard(&shard)?;
            return Err(StoreError::AlreadyExists { key: *key });
        }
        let name = format!("{}.part", Uuid::now_v7());
        let mut file = File::from(
            openat(
                &staging,
                name.as_str(),
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::RUSR | Mode::WUSR,
            )
            .map_err(io_error("create staging file"))?,
        );
        let guard = StagingGuard { staging, name };
        #[cfg(test)]
        let fault = self.take_write_fault();
        #[cfg(test)]
        if let Some(
            WriteFault::MidWriteInterrupted { after_bytes } | WriteFault::NoSpace { after_bytes },
        ) = fault
        {
            file.write_all(&bytes[..after_bytes.min(bytes.len())])
                .map_err(|e| classify_io("write staging bytes", e))?;
            let kind = if matches!(fault, Some(WriteFault::NoSpace { .. })) {
                io::ErrorKind::StorageFull
            } else {
                io::ErrorKind::Interrupted
            };
            return Err(classify_io("write staging bytes", kind.into()));
        }
        for chunk in bytes.chunks(WRITE_CHUNK_BYTES) {
            file.write_all(chunk)
                .map_err(|e| classify_io("write staging bytes", e))?;
        }
        file.flush()
            .map_err(|e| classify_io("flush staging file", e))?;
        #[cfg(test)]
        if matches!(fault, Some(WriteFault::FileSync)) {
            return Err(classify_io(
                "sync staging file",
                io::ErrorKind::Other.into(),
            ));
        }
        file.sync_all()
            .map_err(|e| classify_io("sync staging file", e))?;
        drop(file);

        match linkat(
            &guard.staging,
            guard.name.as_str(),
            &shard,
            key.as_str(),
            AtFlags::empty(),
        ) {
            Ok(()) => {
                self.sync_shard(&shard)?;
                Ok(ObjectReceipt {
                    key: *key,
                    bytes: bytes.len() as u64,
                    digest: ContentDigest::of_bytes(bytes),
                })
            }
            Err(Errno::EXIST) => {
                object_exists(&shard, key)?;
                self.sync_shard(&shard)?;
                Err(StoreError::AlreadyExists { key: *key })
            }
            Err(e) => Err(io_error("publish object")(e)),
        }
    }

    fn read(&self, key: &ObjectKey) -> Result<Vec<u8>, StoreError> {
        let missing = StoreError::NotFound { key: *key };
        let shard = self.existing_shard(key)?.ok_or_else(|| missing.clone())?;
        if !object_exists(&shard, key)? {
            return Err(missing);
        }
        let mut file = match openat(
            &shard,
            key.as_str(),
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => File::from(fd),
            Err(Errno::NOENT) => return Err(missing),
            Err(e) => return Err(io_error("open object")(e)),
        };
        let meta = file
            .metadata()
            .map_err(|e| classify_io("stat opened object", e))?;
        if !meta.is_file() || meta.mode() & 0o077 != 0 {
            return Err(unsafe_path("expected private regular object"));
        }
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)
            .map_err(|e| classify_io("read object bytes", e))?;
        Ok(buf)
    }

    fn size(&self, key: &ObjectKey) -> Result<u64, StoreError> {
        let missing = StoreError::NotFound { key: *key };
        let shard = self.existing_shard(key)?.ok_or_else(|| missing.clone())?;
        match object_stat(&shard, key)? {
            Some(stat) => u64::try_from(stat.st_size).map_err(|_| unsafe_path("negative size")),
            None => Err(missing),
        }
    }

    fn delete(&self, key: &ObjectKey) -> Result<DeleteOutcome, StoreError> {
        let Some(shard) = self.existing_shard(key)? else {
            return Ok(DeleteOutcome::AlreadyAbsent);
        };
        let outcome = if object_exists(&shard, key)? {
            match unlinkat(&shard, key.as_str(), AtFlags::empty()) {
                Ok(()) => DeleteOutcome::Deleted,
                Err(Errno::NOENT) => DeleteOutcome::AlreadyAbsent,
                Err(e) => return Err(io_error("delete object")(e)),
            }
        } else {
            DeleteOutcome::AlreadyAbsent
        };
        // A previous unlink may have succeeded before its sync failed. Retry the sync too.
        self.sync_shard(&shard)?;
        Ok(outcome)
    }
}

struct StagingGuard {
    staging: File,
    name: String,
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = unlinkat(&self.staging, self.name.as_str(), AtFlags::empty());
    }
}

fn object_stat(shard: &File, key: &ObjectKey) -> Result<Option<Stat>, StoreError> {
    match statat(shard, key.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => {
            Ok(Some(stat))
        }
        Ok(_) => Err(unsafe_path("object is not a regular file")),
        Err(Errno::NOENT) => Ok(None),
        Err(e) => Err(io_error("stat object")(e)),
    }
}

fn object_exists(shard: &File, key: &ObjectKey) -> Result<bool, StoreError> {
    Ok(object_stat(shard, key)?.is_some())
}

/// The entries of a directory, without `.` and `..`.
fn names(dir: &File) -> Result<Vec<OsString>, StoreError> {
    let mut found = Vec::new();
    for entry in Dir::read_from(dir).map_err(io_error("read store directory"))? {
        let entry = entry.map_err(io_error("iterate store directory"))?;
        let name = entry.file_name().to_bytes();
        if !matches!(name, b"." | b"..") {
            found.push(OsStr::from_bytes(name).to_os_string());
        }
    }
    Ok(found)
}

/// Opens a shard directory by its two hexadecimal digits; anything else is foreign.
fn shard_dir(
    parent: &File,
    name: &OsStr,
    found: &mut Inventory,
) -> Result<Option<File>, StoreError> {
    if name.len() != 2 || !name.as_bytes().iter().all(u8::is_ascii_hexdigit) {
        found.foreign += 1;
        return Ok(None);
    }
    private_dir(parent, name)
}

fn identity(dir: &File) -> Result<(u64, u64), StoreError> {
    let meta = dir
        .metadata()
        .map_err(|e| classify_io("stat store root", e))?;
    Ok((meta.dev(), meta.ino()))
}

fn open_dir(parent: &File, name: &OsStr) -> Result<Option<File>, StoreError> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    match openat(parent, name, flags, Mode::empty()) {
        Ok(fd) => Ok(Some(File::from(fd))),
        Err(Errno::NOENT) => Ok(None),
        Err(e) => Err(io_error("open directory")(e)),
    }
}

fn private_dir(parent: &File, name: &OsStr) -> Result<Option<File>, StoreError> {
    let Some(dir) = open_dir(parent, name)? else {
        return Ok(None);
    };
    let meta = dir
        .metadata()
        .map_err(|e| classify_io("stat private directory", e))?;
    if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(unsafe_path(
            "store directory must be private and owned by the service",
        ));
    }
    Ok(Some(dir))
}

fn required_dir(parent: &File, name: &OsStr) -> Result<File, StoreError> {
    private_dir(parent, name)?
        .ok_or_else(|| classify_io("missing store directory", Errno::NOENT.into()))
}

fn ensure_dir(parent: &File, name: &OsStr) -> Result<File, StoreError> {
    if let Some(dir) = private_dir(parent, name)? {
        return Ok(dir);
    }
    match mkdirat(parent, name, Mode::RWXU) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(e) => return Err(io_error("create directory")(e)),
    }
    let dir = required_dir(parent, name)?;
    sync_dir(parent)?;
    Ok(dir)
}

fn open_root(path: &Path, create: bool) -> Result<File, StoreError> {
    let name = path
        .file_name()
        .ok_or_else(|| unsafe_path("missing media directory name"))?;
    let mut parent = File::open("/").map_err(|e| classify_io("open filesystem root", e))?;
    for part in path.parent().into_iter().flat_map(Path::components) {
        if let Component::Normal(segment) = part {
            parent = open_dir(&parent, segment)?
                .ok_or_else(|| classify_io("missing ancestor", Errno::NOENT.into()))?;
        }
    }
    if create {
        ensure_dir(&parent, name)
    } else {
        required_dir(&parent, name)
    }
}

// The final components may not exist yet. Reject aliases even when only an
// ancestor exists, then compare component-wise (not as string prefixes).
fn validate_layout(root: &Path, forbidden: &[PathBuf]) -> Result<(), StoreError> {
    fn resolved(path: &Path) -> Result<PathBuf, StoreError> {
        if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
            return Err(unsafe_path("expected absolute path without traversal"));
        }
        let mut cursor = PathBuf::new();
        for part in path.components() {
            cursor.push(part);
            match fs::symlink_metadata(&cursor) {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => return Err(unsafe_path("symlink or non-directory in configuration")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    cursor.pop();
                    break;
                }
                Err(e) => return Err(classify_io("check configured directory", e)),
            }
        }
        let existing = fs::canonicalize(&cursor).map_err(|e| classify_io("resolve ancestor", e))?;
        Ok(existing.join(
            path.strip_prefix(&cursor)
                .map_err(|_| unsafe_path("invalid path"))?,
        ))
    }
    let root = resolved(root)?;
    for prefix in forbidden {
        let prefix = resolved(prefix)?;
        if root.starts_with(&prefix) || prefix.starts_with(&root) {
            return Err(unsafe_path("media root overlaps a forbidden prefix"));
        }
    }
    Ok(())
}

fn sync_dir(dir: &File) -> Result<(), StoreError> {
    dir.sync_all().map_err(|e| classify_io("sync directory", e))
}

fn unsafe_path(detail: &str) -> StoreError {
    StoreError::UnsafePath {
        detail: detail.into(),
    }
}

fn io_error(context: &'static str) -> impl FnOnce(Errno) -> StoreError {
    move |e| classify_io(context, e.into())
}

fn classify_io(context: &str, err: io::Error) -> StoreError {
    let detail = format!("{context}: {err}");
    match Errno::from_io_error(&err) {
        Some(Errno::NOSPC | Errno::DQUOT) => StoreError::QuotaOrNoSpace { detail },
        Some(Errno::LOOP | Errno::NOTDIR) => StoreError::UnsafePath { detail },
        _ if err.kind() == io::ErrorKind::StorageFull => StoreError::QuotaOrNoSpace { detail },
        _ => StoreError::Unavailable { detail },
    }
}
