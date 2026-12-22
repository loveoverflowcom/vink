//! Shared contract verification suite for any [`MediaStore`] implementation.
//!
//! Runs the exact same behavioral assertions (roundtrip, immutability, concurrent same-key
//! race, missing vs delete idempotency) against both [`crate::LocalFsStore`] and
//! [`crate::MemoryMediaStore`], and can be reused by future object-store adapters.

use std::sync::{Arc, Barrier};
use std::thread;

use crate::domain::{ContentDigest, DeleteOutcome, MediaStore, ObjectKey, StoreError};

/// Verifies core [`MediaStore`] invariants against `store`:
/// - `put_new` returns exact byte length and SHA-256 digest and `read` returns identical bytes
/// - second `put_new` on the same key fails with [`StoreError::AlreadyExists`] without overwriting
/// - missing keys return [`StoreError::NotFound`]
/// - repeated `delete` is idempotent (`Deleted` then `AlreadyAbsent`), and subsequent `read` returns `NotFound`
/// - concurrent writers racing on the same key yield exactly one winner whose bytes remain intact
pub fn assert_media_store_contract<S: MediaStore + 'static>(store: Arc<S>) {
    // 1. Missing key returns NotFound (not Unavailable).
    let absent = ObjectKey::generate();
    let missing = StoreError::NotFound { key: absent };
    assert_eq!(store.read(&absent), Err(missing.clone()));
    assert_eq!(store.size(&absent), Err(missing));

    // 2. put_new + exact byte roundtrip + digest verification.
    let key = ObjectKey::generate();
    let payload_a = b"vink-immutable-media-payload-alpha-\x00\xff\x10\x20".to_vec();
    let expected_digest = ContentDigest::of_bytes(&payload_a);
    let receipt = store
        .put_new(&key, &payload_a)
        .expect("initial put_new must succeed");
    assert_eq!(receipt.key, key);
    assert_eq!(receipt.bytes, payload_a.len() as u64);
    assert_eq!(receipt.digest, expected_digest);
    assert_eq!(store.read(&key).expect("read committed object"), payload_a);
    assert_eq!(store.size(&key), Ok(payload_a.len() as u64));

    // 3. Immutability: second put_new on the same key must fail without overwriting.
    let payload_b = b"mutated-payload-must-never-overwrite".to_vec();
    assert_eq!(
        store.put_new(&key, &payload_b),
        Err(StoreError::AlreadyExists { key })
    );
    assert_eq!(
        store.read(&key).expect("original bytes preserved"),
        payload_a
    );

    // 4. Idempotent delete.
    assert_eq!(
        store.delete(&key).expect("first delete removes object"),
        DeleteOutcome::Deleted
    );
    assert_eq!(
        store.delete(&key).expect("repeated delete is safe"),
        DeleteOutcome::AlreadyAbsent
    );
    assert_eq!(store.read(&key), Err(StoreError::NotFound { key }));

    // 5. Concurrent same-key race: exactly one writer wins, no corruption.
    let race_key = ObjectKey::generate();
    let writers = 8usize;
    let barrier = Arc::new(Barrier::new(writers));
    let mut handles = Vec::with_capacity(writers);
    for id in 0..writers {
        let store = Arc::clone(&store);
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            let payload = vec![u8::try_from(id + 1).expect("small thread id"); 4096];
            barrier.wait();
            let outcome = store.put_new(&race_key, &payload);
            (payload, outcome)
        }));
    }
    let mut winners = Vec::new();
    let mut losers = 0usize;
    for handle in handles {
        let (payload, outcome) = handle.join().expect("writer thread finished");
        match outcome {
            Ok(receipt) => {
                assert_eq!(receipt.key, race_key);
                assert_eq!(receipt.bytes, payload.len() as u64);
                assert_eq!(receipt.digest, ContentDigest::of_bytes(&payload));
                winners.push(payload);
            }
            Err(StoreError::AlreadyExists { key }) if key == race_key => {
                losers += 1;
            }
            Err(other) => panic!("unexpected race error: {other}"),
        }
    }
    assert_eq!(winners.len(), 1, "exactly one concurrent writer must win");
    assert_eq!(losers, writers - 1);
    assert_eq!(
        store.read(&race_key).expect("winner bytes readable"),
        winners[0]
    );
    assert_eq!(
        store.delete(&race_key).expect("cleanup race object"),
        DeleteOutcome::Deleted
    );
}
