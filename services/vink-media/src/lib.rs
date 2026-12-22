//! `vink-media` — internal still-image normalization, media object identity, storage contract,
//! local filesystem backend, and migration/rollback verification helpers.
//!
//! Callers interact with [`ObjectKey`] and [`MediaStore`] without knowing physical
//! filesystem paths or concrete storage backends.

pub mod conformance;
pub mod domain;
#[cfg(feature = "image")]
pub mod image;
#[cfg(unix)]
pub mod local_fs;
pub mod memory;
pub mod migration;

pub use domain::{
    ContentDigest, DeleteOutcome, DigestError, MediaStore, ObjectKey, ObjectKeyError,
    ObjectReceipt, StoreError,
};
#[cfg(unix)]
pub use local_fs::{Capacity, Inventory, LocalFsConfig, LocalFsStore};
pub use memory::MemoryMediaStore;
pub use migration::{
    ActiveStore, DestinationState, FallbackMediaStore, MigrationError, MigrationReceipt,
    copy_and_verify_object,
};

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    use crate::conformance::assert_media_store_contract;
    use crate::local_fs::WriteFault;
    use crate::{
        ActiveStore, ContentDigest, DeleteOutcome, DestinationState, FallbackMediaStore,
        LocalFsConfig, LocalFsStore, MediaStore, MemoryMediaStore, MigrationError, ObjectKey,
        ObjectKeyError, StoreError, copy_and_verify_object,
    };

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let unique = uuid::Uuid::now_v7();
            let path = std::env::temp_dir().join(format!("vink-media-{label}-{unique}"));
            fs::create_dir_all(&path).expect("create temp test dir");
            Self {
                path: path.canonicalize().unwrap(),
            }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o700));
            }
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn object_key_rejects_filenames_urls_extensions_and_traversal() {
        let generated = ObjectKey::generate();
        assert_eq!(ObjectKey::parse(generated.as_str()), Ok(generated));
        let (s1, s2) = generated.shard_segments();
        assert_eq!(s1.len(), 2);
        assert_eq!(s2.len(), 2);

        for bad in [
            "",
            "photo.webp",
            "avatar.png",
            "../019b8000-0000-7000-8000-000000000001",
            "a/b/019b8000-0000-7000-8000-000000000001",
            r"..\019b8000-0000-7000-8000-000000000001",
            "019b8000-0000-7000-8000-000000000001.webp",
            "https://vink.vn/media/019b8000-0000-7000-8000-000000000001",
            "vink-media:019b8000-0000-7000-8000-000000000001",
            "019B8000-0000-7000-8000-000000000001",
            "019b8000000070008000000000000001",
            "019b8000-0000-7000-8000-000000000001\0",
            " 019b8000-0000-7000-8000-000000000001",
        ] {
            assert_eq!(
                ObjectKey::parse(bad),
                Err(ObjectKeyError::InvalidFormat),
                "input `{bad:?}` must be rejected"
            );
        }
    }

    #[test]
    fn shared_contract_suite_passes_for_memory_and_local_fs_stores() {
        assert_media_store_contract(Arc::new(MemoryMediaStore::new()));
        assert_media_store_contract(Arc::new(FallbackMediaStore::new(
            MemoryMediaStore::new(),
            MemoryMediaStore::new(),
            ActiveStore::Secondary,
        )));

        let temp = TempDir::new("contract");
        let store = LocalFsStore::open(LocalFsConfig::new(temp.path().join("media")))
            .expect("open local fs store");
        assert_media_store_contract(Arc::new(store));
    }

    #[test]
    fn local_fs_persists_exact_bytes_across_reopen() {
        let temp = TempDir::new("reopen");
        let root = temp.path().join("media");
        let key = ObjectKey::generate();
        let payload: Vec<u8> = (0..150_000).map(|i| (i % 251) as u8).collect();
        let expected_digest = ContentDigest::of_bytes(&payload);

        {
            let store = LocalFsStore::open(LocalFsConfig::new(&root)).expect("open first");
            let receipt = store.put_new(&key, &payload).expect("put_new");
            assert_eq!(receipt.bytes, payload.len() as u64);
            assert_eq!(receipt.digest, expected_digest);
            // Physical path has no extension.
            assert!(store.object_path_for_test(&key).extension().is_none());
        }

        // Reopen fresh instance pointing at the same directory.
        let reopened = LocalFsStore::open(LocalFsConfig::new(&root)).expect("reopen");
        let read_back = reopened.read(&key).expect("read after reopen");
        assert_eq!(read_back, payload);
        assert_eq!(ContentDigest::of_bytes(&read_back), expected_digest);
    }

    #[test]
    fn local_fs_mid_write_interruption_and_no_space_leave_no_partial_object_or_staging_file() {
        let temp = TempDir::new("faults");
        let store =
            LocalFsStore::open(LocalFsConfig::new(temp.path().join("media"))).expect("open store");
        let payload = vec![0xABu8; 200_000];

        // 1. Mid-write interruption leaves no partial object and no orphan staging file.
        let key_interrupted = ObjectKey::generate();
        store.inject_next_write_fault(WriteFault::MidWriteInterrupted {
            after_bytes: 50_000,
        });
        let err = store
            .put_new(&key_interrupted, &payload)
            .expect_err("mid-write fault must fail");
        assert!(matches!(err, StoreError::Unavailable { .. }), "{err:?}");
        assert_eq!(
            store.read(&key_interrupted),
            Err(StoreError::NotFound {
                key: key_interrupted
            })
        );
        assert_eq!(
            fs::read_dir(store.staging_dir_for_test())
                .expect("read staging dir")
                .count(),
            0,
            "staging temp file must be cleaned up after mid-write error"
        );

        // 2. Simulated ENOSPC returns QuotaOrNoSpace, leaves no partial object, and allows retry.
        let key_nospace = ObjectKey::generate();
        store.inject_next_write_fault(WriteFault::NoSpace {
            after_bytes: 70_000,
        });
        let err = store
            .put_new(&key_nospace, &payload)
            .expect_err("no-space fault must fail");
        assert!(matches!(err, StoreError::QuotaOrNoSpace { .. }), "{err:?}");
        assert_eq!(
            store.read(&key_nospace),
            Err(StoreError::NotFound { key: key_nospace })
        );
        assert_eq!(
            fs::read_dir(store.staging_dir_for_test())
                .expect("read staging dir")
                .count(),
            0,
            "staging temp file must be cleaned up after ENOSPC"
        );

        // Subsequent write for the same key succeeds cleanly once space is available.
        let receipt = store
            .put_new(&key_nospace, &payload)
            .expect("retry put_new after failed write succeeds");
        assert_eq!(receipt.bytes, payload.len() as u64);
        assert_eq!(store.read(&key_nospace).expect("read after retry"), payload);
    }

    #[test]
    fn local_fs_distinguishes_missing_object_from_store_unavailable() {
        let temp = TempDir::new("unavailable");
        let root = temp.path().join("media");
        let store = LocalFsStore::open(LocalFsConfig::new(&root)).expect("open store");
        let missing_key = ObjectKey::generate();

        // Healthy store -> NotFound.
        assert_eq!(
            store.read(&missing_key),
            Err(StoreError::NotFound { key: missing_key })
        );

        // Simulate unmounted/missing backing directory -> Unavailable (NEVER NotFound or AlreadyAbsent).
        fs::remove_dir_all(&root).expect("remove backing root");
        assert!(matches!(
            store.read(&missing_key),
            Err(StoreError::Unavailable { .. })
        ));
        assert!(matches!(
            store.delete(&missing_key),
            Err(StoreError::Unavailable { .. })
        ));
    }

    #[test]
    fn local_fs_rejects_relative_root_parent_dir_and_webroot_overlap() {
        let temp = TempDir::new("config");
        let webroot = temp.path().join("site");
        fs::create_dir_all(&webroot).expect("create webroot");

        assert!(matches!(
            LocalFsStore::open(LocalFsConfig::new("relative/media")),
            Err(StoreError::UnsafePath { .. })
        ));
        assert!(matches!(
            LocalFsStore::open(LocalFsConfig::new(temp.path().join("a/../media"))),
            Err(StoreError::UnsafePath { .. })
        ));
        // Inside webroot.
        assert!(matches!(
            LocalFsStore::open(
                LocalFsConfig::new(webroot.join("media")).with_forbidden_prefix(&webroot)
            ),
            Err(StoreError::UnsafePath { .. })
        ));
        // Equal to webroot.
        assert!(matches!(
            LocalFsStore::open(LocalFsConfig::new(&webroot).with_forbidden_prefix(&webroot)),
            Err(StoreError::UnsafePath { .. })
        ));
        // Ancestor of webroot.
        assert!(matches!(
            LocalFsStore::open(LocalFsConfig::new(temp.path()).with_forbidden_prefix(&webroot)),
            Err(StoreError::UnsafePath { .. })
        ));
        // Sibling outside webroot is allowed.
        let sibling = temp.path().join("media-private");
        assert!(
            LocalFsStore::open(LocalFsConfig::new(&sibling).with_forbidden_prefix(&webroot))
                .is_ok()
        );
    }

    #[cfg(unix)]
    #[test]
    fn local_fs_rejects_untrusted_symlinks_at_root_shard_and_object() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new("symlinks");
        let outside = temp.path().join("outside");
        fs::create_dir_all(&outside).expect("create outside dir");
        let secret = outside.join("secret.txt");
        fs::write(&secret, b"top-secret").expect("write secret");

        // 1. Symlink root is rejected on open.
        let symlink_root = temp.path().join("media-link");
        symlink(&outside, &symlink_root).expect("create root symlink");
        assert!(matches!(
            LocalFsStore::open(LocalFsConfig::new(&symlink_root)),
            Err(StoreError::UnsafePath { .. })
        ));

        // 2. Symlink planted at object path is rejected on read, put_new, and delete.
        let store_root = temp.path().join("media");
        let store = LocalFsStore::open(LocalFsConfig::new(&store_root)).expect("open real store");
        let key_obj = ObjectKey::generate();
        let target_path = store.object_path_for_test(&key_obj);
        store.put_new(&key_obj, b"initial").unwrap();
        store.delete(&key_obj).unwrap();
        symlink(&secret, &target_path).expect("plant object symlink");

        assert!(matches!(
            store.read(&key_obj),
            Err(StoreError::UnsafePath { .. })
        ));
        assert!(matches!(
            store.put_new(&key_obj, b"bytes"),
            Err(StoreError::UnsafePath { .. })
        ));
        assert!(matches!(
            store.delete(&key_obj),
            Err(StoreError::UnsafePath { .. })
        ));
        // The outside secret file must remain untouched.
        assert_eq!(fs::read(&secret).expect("secret untouched"), b"top-secret");

        // 3. Symlink planted at intermediate shard directory is rejected.
        let key_shard = ObjectKey::generate();
        let (s1, _s2) = key_shard.shard_segments();
        let shard1_path = store_root.join("objects").join(s1);
        let _ = fs::remove_dir_all(&shard1_path);
        symlink(&outside, &shard1_path).expect("plant shard symlink");
        assert!(matches!(
            store.read(&key_shard),
            Err(StoreError::UnsafePath { .. })
        ));
        assert!(matches!(
            store.put_new(&key_shard, b"bytes"),
            Err(StoreError::UnsafePath { .. })
        ));
    }

    #[test]
    fn local_fs_prunes_stale_staging_files_without_touching_committed_objects() {
        let temp = TempDir::new("prune");
        let store =
            LocalFsStore::open(LocalFsConfig::new(temp.path().join("media"))).expect("open store");
        let key = ObjectKey::generate();
        store.put_new(&key, b"committed").expect("put_new");

        let orphan = store.staging_dir_for_test().join("abandoned-crash.part");
        fs::write(&orphan, b"half-written").expect("write orphan staging file");

        let link = store.staging_dir_for_test().join("linked.part");
        std::os::unix::fs::symlink(store.object_path_for_test(&key), &link).unwrap();
        let keep = store.staging_dir_for_test().join("keep");
        fs::write(&keep, b"keep").unwrap();
        assert_eq!(
            store
                .prune_staging_older_than(Duration::from_secs(3600))
                .unwrap(),
            0
        );
        // The dry run names the same files and leaves them.
        assert_eq!(store.count_staging_older_than(Duration::ZERO), Ok(1));
        assert!(orphan.exists());
        let removed = store
            .prune_staging_older_than(Duration::ZERO)
            .expect("prune staging");
        assert_eq!(removed, 1);
        assert!(!orphan.exists());
        assert!(link.is_symlink() && keep.is_file());
        assert_eq!(
            store.read(&key).expect("committed object intact"),
            b"committed"
        );
    }

    #[test]
    fn an_unmounted_volume_is_an_error_and_never_an_empty_store() {
        let temp = TempDir::new("mount");
        let root = temp.path().join("media");
        let config = || LocalFsConfig::new(&root);
        // Neither an absent root nor the bare mount point becomes a store.
        for prepare in [false, true] {
            if prepare {
                fs::create_dir(&root).unwrap();
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
            }
            assert!(matches!(
                LocalFsStore::open_existing(config()),
                Err(StoreError::Unavailable { .. })
            ));
            assert!(!root.join("objects").exists());
        }
        let key = ObjectKey::generate();
        LocalFsStore::open(config())
            .unwrap()
            .put_new(&key, b"anh")
            .unwrap();
        let store = LocalFsStore::open_existing(config()).unwrap();
        assert_eq!(store.read(&key).unwrap(), b"anh");
    }

    #[test]
    fn the_inventory_lists_objects_and_only_counts_what_it_does_not_own() {
        let temp = TempDir::new("inventory");
        let store = LocalFsStore::open(LocalFsConfig::new(temp.path().join("media"))).unwrap();
        assert_eq!(store.inventory().unwrap(), crate::Inventory::default());
        let mut keys: Vec<_> = (0..5).map(|_| ObjectKey::generate()).collect();
        for key in &keys {
            store.put_new(key, b"anh").unwrap();
        }
        let shard = store.object_path_for_test(&keys[0]);
        fs::write(shard.with_file_name("ghi-chu.txt"), b"x").unwrap();
        fs::write(temp.path().join("media/objects/lost+found"), b"x").unwrap();
        fs::write(store.staging_dir_for_test().join("a.part"), b"x").unwrap();
        let mut found = store.inventory().unwrap();
        found.objects.sort_unstable();
        keys.sort_unstable();
        assert_eq!((found.objects, found.foreign), (keys, 2));

        let capacity = store.capacity().unwrap();
        assert!(capacity.total_bytes >= capacity.available_bytes && capacity.total_bytes > 0);
    }

    #[test]
    fn migration_verifies_digest_detects_corruption_and_supports_rollback_without_markdown_change()
    {
        let temp = TempDir::new("migration");
        let local_a = LocalFsStore::open(LocalFsConfig::new(temp.path().join("store-a")))
            .expect("open local store A");
        let remote_b = MemoryMediaStore::new();

        // Markdown holds only stable ObjectKey IDs (e.g. `![Anh](vink-media:<key>)`), never paths.
        let key_old = ObjectKey::generate();
        let bytes_old = b"image-bytes-from-local-store".to_vec();
        let receipt_old = local_a
            .put_new(&key_old, &bytes_old)
            .expect("put_new old on A");

        // Copy object A -> B with digest + size verification.
        let migrated = copy_and_verify_object(
            &local_a,
            &remote_b,
            &key_old,
            &receipt_old.digest,
            receipt_old.bytes,
        )
        .expect("verified migration succeeds");
        assert_eq!(migrated.key, key_old);
        assert_eq!(migrated.destination_state, DestinationState::Copied);

        // Repeating migration is idempotent and verifies destination digest again.
        let repeated = copy_and_verify_object(
            &local_a,
            &remote_b,
            &key_old,
            &receipt_old.digest,
            receipt_old.bytes,
        )
        .expect("idempotent re-verification succeeds");
        assert_eq!(
            repeated.destination_state,
            DestinationState::AlreadyPresentVerified
        );

        // Tampered destination is caught by digest verification.
        let key_corrupt = ObjectKey::generate();
        let bytes_good = b"good-bytes-12345".to_vec();
        let receipt_good = local_a
            .put_new(&key_corrupt, &bytes_good)
            .expect("put_new good");
        remote_b.corrupt_bytes_for_test(&key_corrupt, b"evil-bytes-12345".to_vec());
        assert!(matches!(
            copy_and_verify_object(
                &local_a,
                &remote_b,
                &key_corrupt,
                &receipt_good.digest,
                receipt_good.bytes,
            ),
            Err(MigrationError::DigestMismatch {
                location: "destination",
                ..
            })
        ));

        // Dual store cutover -> write new object on B -> rollback to A without changing Markdown keys.
        let router = FallbackMediaStore::new(local_a, remote_b, ActiveStore::Secondary);
        let key_new_on_b = ObjectKey::generate();
        let bytes_new = b"written-during-cutover-on-secondary".to_vec();
        router
            .put_new(&key_new_on_b, &bytes_new)
            .expect("write new on secondary");

        // Roll back write target to Primary (LocalFsStore).
        router.set_write_target(ActiveStore::Primary);
        assert_eq!(router.write_target(), ActiveStore::Primary);

        // Old object (on A) and cutover object (only on B) are both readable via unchanged ObjectKeys.
        assert_eq!(router.read(&key_old).expect("read old on A"), bytes_old);
        assert_eq!(
            router
                .read(&key_new_on_b)
                .expect("read B object after rollback"),
            bytes_new
        );

        // New write after rollback lands on Primary (A).
        let key_after_rollback = ObjectKey::generate();
        router
            .put_new(&key_after_rollback, b"after-rollback")
            .expect("write after rollback");
        assert_eq!(
            router
                .primary()
                .read(&key_after_rollback)
                .expect("stored on primary"),
            b"after-rollback"
        );

        // Delete revokes across BOTH stores.
        assert_eq!(
            router.delete(&key_old).expect("delete from both stores"),
            DeleteOutcome::Deleted
        );
        assert_eq!(
            router.primary().read(&key_old),
            Err(StoreError::NotFound { key: key_old })
        );
        assert_eq!(
            router.secondary().read(&key_old),
            Err(StoreError::NotFound { key: key_old })
        );

        // Primary outage must NOT silently hide Unavailable behind Secondary fallback.
        router
            .secondary()
            .set_unavailable(Some("simulated outage".into()));
        router.set_write_target(ActiveStore::Secondary);
        assert!(matches!(
            router.read(&key_after_rollback),
            Err(StoreError::Unavailable { .. })
        ));
    }

    #[test]
    fn cutover_cannot_shadow_an_existing_key() {
        let store = FallbackMediaStore::new(
            MemoryMediaStore::new(),
            MemoryMediaStore::new(),
            ActiveStore::Primary,
        );
        let key = ObjectKey::generate();
        store.put_new(&key, b"original").unwrap();
        store.set_write_target(ActiveStore::Secondary);
        assert_eq!(
            store.put_new(&key, b"different"),
            Err(StoreError::AlreadyExists { key })
        );
        assert_eq!(store.read(&key).unwrap(), b"original");
        store.primary().set_unavailable(Some("offline".into()));
        assert!(matches!(
            store.put_new(&ObjectKey::generate(), b"new"),
            Err(StoreError::Unavailable { .. })
        ));
    }

    #[test]
    fn delete_attempts_both_stores_even_on_partial_failure() {
        let store = FallbackMediaStore::new(
            MemoryMediaStore::new(),
            MemoryMediaStore::new(),
            ActiveStore::Secondary,
        );
        let key = ObjectKey::generate();
        store.put_new(&key, b"private").unwrap();
        store.primary().set_unavailable(Some("offline".into()));
        assert!(matches!(
            store.delete(&key),
            Err(StoreError::Unavailable { .. })
        ));
        assert_eq!(
            store.secondary().read(&key),
            Err(StoreError::NotFound { key })
        );
        store.primary().set_unavailable(None);
        assert_eq!(store.delete(&key), Ok(DeleteOutcome::AlreadyAbsent));
    }

    #[test]
    fn migration_checks_length_and_digest_on_both_sides() {
        let source = MemoryMediaStore::new();
        let dest = MemoryMediaStore::new();
        let key = ObjectKey::generate();
        let receipt = source.put_new(&key, b"abc").unwrap();
        assert_eq!(
            receipt.digest.to_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let copy = || copy_and_verify_object(&source, &dest, &key, &receipt.digest, receipt.bytes);
        source.corrupt_bytes_for_test(&key, b"a".to_vec());
        assert!(matches!(
            copy(),
            Err(MigrationError::SizeMismatch {
                location: "source",
                ..
            })
        ));
        source.corrupt_bytes_for_test(&key, b"abd".to_vec());
        assert!(matches!(
            copy(),
            Err(MigrationError::DigestMismatch {
                location: "source",
                ..
            })
        ));
        assert!(dest.is_empty());
        source.corrupt_bytes_for_test(&key, b"abc".to_vec());
        dest.put_new(&key, b"ab").unwrap();
        assert!(matches!(
            copy(),
            Err(MigrationError::SizeMismatch {
                location: "destination",
                ..
            })
        ));
        dest.corrupt_bytes_for_test(&key, b"abd".to_vec());
        assert!(matches!(
            copy(),
            Err(MigrationError::DigestMismatch {
                location: "destination",
                ..
            })
        ));
    }

    #[test]
    fn rejects_symlink_ancestors_and_missing_webroot_below_alias() {
        use std::os::unix::fs::symlink;
        let temp = TempDir::new("ancestor");
        let alias = temp.path().join("alias");
        symlink(temp.path(), &alias).unwrap();
        let root = temp.path().join("media");
        assert!(matches!(
            LocalFsStore::open(LocalFsConfig::new(alias.join("media"))),
            Err(StoreError::UnsafePath { .. })
        ));
        assert!(!root.exists());
        assert!(matches!(
            LocalFsStore::open(
                LocalFsConfig::new(&root).with_forbidden_prefix(alias.join("media/static"))
            ),
            Err(StoreError::UnsafePath { .. })
        ));
        assert!(!root.exists());
        assert!(matches!(
            LocalFsStore::open(LocalFsConfig::new(&root).with_forbidden_prefix("site")),
            Err(StoreError::UnsafePath { .. })
        ));
    }

    #[test]
    fn rejects_public_store_and_symlinks_in_live_layout() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let temp = TempDir::new("layout");
        let root = temp.path().join("media");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            LocalFsStore::open(LocalFsConfig::new(&root)),
            Err(StoreError::UnsafePath { .. })
        ));
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let store = LocalFsStore::open(LocalFsConfig::new(&root)).unwrap();
        let key = ObjectKey::generate();
        store.put_new(&key, b"private").unwrap();
        let path = store.object_path_for_test(&key);
        let shard = path.parent().unwrap();
        for dir in [
            shard,
            shard.parent().unwrap(),
            &root.join("objects"),
            &root.join(".staging"),
            &root,
        ] {
            assert_eq!(
                fs::metadata(dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
            let moved = temp.path().join("moved");
            fs::rename(dir, &moved).unwrap();
            symlink(&moved, dir).unwrap();
            assert!(matches!(
                store.put_new(&key, b"other"),
                Err(StoreError::UnsafePath { .. })
            ));
            if dir != root.join(".staging") {
                assert!(matches!(
                    store.read(&key),
                    Err(StoreError::UnsafePath { .. })
                ));
                assert!(matches!(
                    store.delete(&key),
                    Err(StoreError::UnsafePath { .. })
                ));
            } else {
                assert!(matches!(
                    store.prune_staging_older_than(Duration::ZERO),
                    Err(StoreError::UnsafePath { .. })
                ));
            }
            fs::remove_file(dir).unwrap();
            fs::rename(moved, dir).unwrap();
        }
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(store.read(&key).unwrap(), b"private");
    }

    #[test]
    fn sync_failures_report_uncertainty_without_partial_bytes() {
        let temp = TempDir::new("sync");
        let root = temp.path().join("media");
        let store = LocalFsStore::open(LocalFsConfig::new(&root)).unwrap();
        let key = ObjectKey::generate();
        store.inject_next_write_fault(WriteFault::FileSync);
        assert!(matches!(
            store.put_new(&key, b"first"),
            Err(StoreError::Unavailable { .. })
        ));
        assert_eq!(store.read(&key), Err(StoreError::NotFound { key }));
        store.inject_next_write_fault(WriteFault::DirectorySync);
        assert!(matches!(
            store.put_new(&key, b"complete"),
            Err(StoreError::Unavailable { .. })
        ));
        assert_eq!(
            fs::read_dir(store.staging_dir_for_test()).unwrap().count(),
            0
        );
        let reopened = LocalFsStore::open(LocalFsConfig::new(root)).unwrap();
        assert_eq!(reopened.read(&key).unwrap(), b"complete");
        // Finding the entry syncs it before reporting it: a caller may confirm these bytes.
        reopened.inject_next_write_fault(WriteFault::DirectorySync);
        assert!(matches!(
            reopened.put_new(&key, b"complete"),
            Err(StoreError::Unavailable { .. })
        ));
        assert_eq!(
            reopened.put_new(&key, b"later"),
            Err(StoreError::AlreadyExists { key })
        );
        reopened.inject_next_write_fault(WriteFault::DirectorySync);
        assert!(matches!(
            reopened.delete(&key),
            Err(StoreError::Unavailable { .. })
        ));
        assert_eq!(reopened.delete(&key), Ok(DeleteOutcome::AlreadyAbsent));
    }

    #[test]
    fn denied_io_is_not_a_missing_object() {
        use std::os::unix::fs::PermissionsExt;
        // A privileged test runner may bypass Unix mode bits.
        if rustix::process::geteuid().is_root() {
            return;
        }
        let temp = TempDir::new("permissions");
        let store = LocalFsStore::open(LocalFsConfig::new(temp.path().join("media"))).unwrap();
        let key = ObjectKey::generate();
        store.put_new(&key, b"private").unwrap();
        let path = store.object_path_for_test(&key);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        let denied = store.read(&key);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(matches!(denied, Err(StoreError::Unavailable { .. })));
        assert_eq!(store.read(&key).unwrap(), b"private");
        let staging = store.staging_dir_for_test();
        fs::set_permissions(&staging, fs::Permissions::from_mode(0o500)).unwrap();
        let other = ObjectKey::generate();
        let denied = store.put_new(&other, b"new");
        fs::set_permissions(&staging, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(matches!(denied, Err(StoreError::Unavailable { .. })));
        assert_eq!(store.read(&other), Err(StoreError::NotFound { key: other }));
    }
}
