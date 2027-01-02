//! Pure-`std` Unix domain socket binding and inode-pinned cleanup for private Vink services.
//!
//! Each service keeps its own async accept loop, HTTP/1.1 `hyper`/`axum` adapter, peer credential
//! type, timeouts, logging and router. This crate owns only the shared filesystem safety boundary:
//! rejecting unsafe parent directory permissions, replacing only stale sockets (never live
//! listeners, regular files or symlinks), binding non-blocking sockets with mode `0660`, and
//! removing a socket file only while its `(device, inode)` still matches the bound socket.

use std::fmt;
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

/// Socket file permissions: owner and group read/write, no access for other users.
pub const SOCKET_MODE: u32 = 0o660;
/// Directory permission bits that are forbidden on the socket's parent (`g-w,o-rwx`).
pub const FORBIDDEN_DIR_MODE_BITS: u32 = 0o027;

#[derive(Debug, PartialEq, Eq)]
pub enum SocketError {
    /// The path or its directory is unsuitable; fixing configuration is required.
    Unsuitable(String),
    /// Another process serves the path, or the filesystem refused an operation.
    Unavailable(String),
}

impl fmt::Display for SocketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsuitable(message) | Self::Unavailable(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for SocketError {}

/// Outcome of [`BoundSocket::remove`].
#[derive(Debug)]
pub enum RemoveOutcome {
    /// The socket file still matched this process's `(dev, ino)` and was removed.
    Removed,
    /// Another file or successor socket now occupies the path; left untouched.
    ReplacedBySuccessor,
    /// The path is already absent or its metadata could not be read.
    AlreadyAbsent,
    /// Removing the matching socket file failed.
    Failed(io::Error),
}

/// The socket file this process created, identified by device and inode.
#[derive(Debug)]
pub struct BoundSocket {
    path: PathBuf,
    device: u64,
    inode: u64,
}

impl BoundSocket {
    /// Path where the socket was bound.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Removes the socket only if the path still holds the file this process bound; a successor
    /// that replaced it keeps its socket. Call this while the listener is open: once it is closed
    /// the filesystem may give a successor's socket the same inode.
    pub fn remove(&self) -> RemoveOutcome {
        match std::fs::symlink_metadata(&self.path) {
            Ok(meta)
                if meta.file_type().is_socket()
                    && meta.dev() == self.device
                    && meta.ino() == self.inode =>
            {
                match std::fs::remove_file(&self.path) {
                    Ok(()) => RemoveOutcome::Removed,
                    Err(error) => RemoveOutcome::Failed(error),
                }
            }
            Ok(_) => RemoveOutcome::ReplacedBySuccessor,
            Err(_) => RemoveOutcome::AlreadyAbsent,
        }
    }
}

/// A newly bound non-blocking [`UnixListener`] paired with its inode-pinned cleanup guard.
#[derive(Debug)]
pub struct BoundListener {
    pub listener: UnixListener,
    pub bound: BoundSocket,
    /// `true` when an existing stale socket at the path was removed before binding.
    pub replaced_stale: bool,
}

/// Checks the directory, replaces only a socket nobody listens on, and binds a non-blocking
/// [`UnixListener`] with mode `0660`.
///
/// The parent directory may grant group search (`x`) and read, never group write or anything to
/// others (`mode & 0o027 == 0`).
pub fn bind(path: &Path) -> Result<BoundListener, SocketError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let directory = std::fs::metadata(parent).map_err(|_| {
        SocketError::Unsuitable(format!("directory {} does not exist", parent.display()))
    })?;
    if !directory.is_dir() || directory.permissions().mode() & FORBIDDEN_DIR_MODE_BITS != 0 {
        return Err(SocketError::Unsuitable(format!(
            "{} must be a directory without access for other users and without group write (chmod g-w,o-rwx)",
            parent.display()
        )));
    }
    let mut replaced_stale = false;
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Ok(existing) if existing.file_type().is_socket() => match UnixStream::connect(path) {
            Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                replaced_stale = true;
                std::fs::remove_file(path).map_err(|error| {
                    SocketError::Unavailable(format!("remove stale socket: {error}"))
                })?;
            }
            Ok(_) => {
                return Err(SocketError::Unavailable(format!(
                    "another process is already serving {}",
                    path.display()
                )));
            }
            Err(error) => {
                return Err(SocketError::Unavailable(format!(
                    "cannot tell whether {} is in use ({error}); refusing to replace it",
                    path.display()
                )));
            }
        },
        Ok(_) => {
            return Err(SocketError::Unsuitable(format!(
                "{} exists and is not a socket; refusing to replace it",
                path.display()
            )));
        }
        Err(error) => {
            return Err(SocketError::Unavailable(format!(
                "inspect socket path: {error}"
            )));
        }
    }
    let listener = UnixListener::bind(path).map_err(|error| {
        SocketError::Unavailable(format!("cannot bind {}: {error}", path.display()))
    })?;
    if let Err(error) = listener.set_nonblocking(true) {
        let _ = std::fs::remove_file(path);
        return Err(SocketError::Unavailable(format!(
            "configure socket {}: {error}",
            path.display()
        )));
    }
    if let Err(error) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(SOCKET_MODE))
    {
        let _ = std::fs::remove_file(path);
        return Err(SocketError::Unavailable(format!(
            "set socket permissions: {error}"
        )));
    }
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) => {
            let _ = std::fs::remove_file(path);
            return Err(SocketError::Unavailable(format!(
                "inspect bound socket: {error}"
            )));
        }
    };
    Ok(BoundListener {
        listener,
        bound: BoundSocket {
            path: path.to_path_buf(),
            device: meta.dev(),
            inode: meta.ino(),
        },
        replaced_stale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn private_dir(name: &str, mode: u32) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vink-sock-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
        dir
    }

    #[test]
    fn directory_must_exist_be_directory_and_restrict_group_write_and_others() {
        let missing =
            std::env::temp_dir().join(format!("vink-sock-{}-missing/s.sock", std::process::id()));
        assert!(matches!(bind(&missing), Err(SocketError::Unsuitable(_))));

        let dir = private_dir("file-parent", 0o700);
        let parent_file = dir.join("not-a-dir");
        std::fs::write(&parent_file, "x").unwrap();
        assert!(matches!(
            bind(&parent_file.join("s.sock")),
            Err(SocketError::Unsuitable(_))
        ));
        std::fs::remove_dir_all(&dir).unwrap();

        for mode in [0o755, 0o770, 0o701, 0o777] {
            let dir = private_dir(&format!("mode{mode:o}"), mode);
            assert!(
                matches!(bind(&dir.join("s.sock")), Err(SocketError::Unsuitable(_))),
                "{mode:o}"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }

        for mode in [0o750, 0o700] {
            let dir = private_dir(&format!("ok{mode:o}"), mode);
            let bound = bind(&dir.join("s.sock")).unwrap();
            assert!(!bound.replaced_stale);
            assert_eq!(bound.bound.path(), dir.join("s.sock"));
            let file_mode = std::fs::metadata(dir.join("s.sock"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(file_mode & 0o777, SOCKET_MODE);
            assert!(matches!(bound.bound.remove(), RemoveOutcome::Removed));
            assert!(matches!(bound.bound.remove(), RemoveOutcome::AlreadyAbsent));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn only_a_stale_socket_is_replaced_and_symlinks_or_files_are_refused() {
        let dir = private_dir("stale", 0o700);
        let path = dir.join("s.sock");

        let live = bind(&path).unwrap();
        assert!(!live.replaced_stale);
        assert!(
            matches!(bind(&path), Err(SocketError::Unavailable(m)) if m.contains("already serving"))
        );
        drop(live.listener); // file stays, nobody listens: stale
        let replaced = bind(&path).unwrap();
        assert!(replaced.replaced_stale);
        assert!(matches!(replaced.bound.remove(), RemoveOutcome::Removed));
        assert!(!path.exists());

        // Regular file is refused and preserved untouched.
        std::fs::write(&path, "data").unwrap();
        assert!(matches!(bind(&path), Err(SocketError::Unsuitable(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "data");
        std::fs::remove_file(&path).unwrap();

        // Symlink pointing to a socket is refused without removing the symlink or target.
        let target = dir.join("target.sock");
        let target_live = bind(&target).unwrap();
        symlink(&target, &path).unwrap();
        assert!(matches!(bind(&path), Err(SocketError::Unsuitable(_))));
        assert!(
            std::fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(target.exists());
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(target_live.bound.remove(), RemoveOutcome::Removed));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removal_spares_a_successor_socket_or_replacement_file() {
        let dir = private_dir("successor", 0o700);
        let path = dir.join("s.sock");
        let first = bind(&path).unwrap();
        // While the first listener is still open, a successor replaces the path.
        std::fs::remove_file(&path).unwrap();
        let second = bind(&path).unwrap();
        assert!(matches!(
            first.bound.remove(),
            RemoveOutcome::ReplacedBySuccessor
        ));
        assert!(
            path.exists(),
            "the first instance removed its successor's socket"
        );
        assert!(matches!(second.bound.remove(), RemoveOutcome::Removed));
        assert!(!path.exists());

        // Replacing with a regular file is also spared.
        let third = bind(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, "other").unwrap();
        assert!(matches!(
            third.bound.remove(),
            RemoveOutcome::ReplacedBySuccessor
        ));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "other");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
