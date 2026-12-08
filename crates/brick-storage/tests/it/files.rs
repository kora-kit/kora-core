use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use brick_command::{JobRegistry, Progress};
use brick_storage::files::{FileKey, FileStore, FileStoreError};
use sha2::{Digest, Sha256};

const CHUNK: usize = 64 * 1024;

fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|index| (index * 31 % 251) as u8).collect()
}

fn store() -> (tempfile::TempDir, FileStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = FileStore::open(dir.path().join("files")).unwrap();
    (dir, store)
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    paths
}

fn only_file(dir: &tempfile::TempDir) -> PathBuf {
    let files = entries(&dir.path().join("files"));
    assert_eq!(files.len(), 1);
    files.into_iter().next().unwrap()
}

#[test]
fn contents_of_every_size_read_back_exactly() {
    let (_dir, store) = store();
    for (index, len) in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 3 * CHUNK + 17]
        .into_iter()
        .enumerate()
    {
        let name = format!("file-{index}");
        let plain = pattern(len);
        let seal = store.write_bytes(&name, &plain).unwrap();
        assert_eq!(seal.size, len as u64);
        assert_eq!(store.read_to_vec(&name, &seal.key).unwrap(), plain);
    }
}

#[test]
fn bytes_at_rest_do_not_contain_the_contents_and_match_the_reported_hash() {
    let (dir, store) = store();
    let plain = b"brick private page ".repeat(4000);
    let seal = store.write_bytes("page", &plain).unwrap();
    let at_rest = fs::read(only_file(&dir)).unwrap();
    assert!(!at_rest.windows(19).any(|window| window == b"brick private page "));
    assert_eq!(hex::encode(Sha256::digest(&at_rest)), seal.ciphertext_sha256);
}

#[test]
fn sealing_the_same_contents_twice_uses_different_keys_and_ciphertexts() {
    let (_dir, store) = store();
    let first = store.write_bytes("a", b"same").unwrap();
    let second = store.write_bytes("b", b"same").unwrap();
    assert_ne!(first.key.as_bytes(), second.key.as_bytes());
    assert_ne!(first.ciphertext_sha256, second.ciphertext_sha256);
}

#[test]
fn a_file_opened_with_another_files_key_is_refused() {
    let (_dir, store) = store();
    store.write_bytes("a", b"alpha").unwrap();
    let other = store.write_bytes("b", b"beta").unwrap();
    assert_eq!(store.read_to_vec("a", &other.key), Err(FileStoreError::Corrupt));
}

#[test]
fn any_changed_byte_is_detected() {
    let (dir, store) = store();
    let seal = store.write_bytes("doc", &pattern(2 * CHUNK + 5)).unwrap();
    let path = only_file(&dir);
    let original = fs::read(&path).unwrap();
    for position in [0, 4, 6, 20, 40, CHUNK, CHUNK + 40, original.len() - 1] {
        let mut changed = original.clone();
        changed[position] ^= 0x01;
        fs::write(&path, &changed).unwrap();
        assert_eq!(
            store.read_to_vec("doc", &seal.key),
            Err(FileStoreError::Corrupt),
            "byte {position}"
        );
    }
}

#[test]
fn truncated_extended_or_reordered_files_are_refused() {
    let (dir, store) = store();
    let seal = store.write_bytes("doc", &pattern(3 * CHUNK)).unwrap();
    let path = only_file(&dir);
    let original = fs::read(&path).unwrap();
    let sealed_chunk = CHUNK + 16;
    let header = original.len() - 3 * sealed_chunk;
    let chunk = |n: usize| original[header + n * sealed_chunk..header + (n + 1) * sealed_chunk].to_vec();
    let at_boundary = original[..header + 2 * sealed_chunk].to_vec();
    let mid_chunk = original[..original.len() - 100].to_vec();
    let header_only = original[..header].to_vec();
    let mut extended = original.clone();
    extended.extend(chunk(2));
    let mut reordered = original[..header].to_vec();
    for n in [1, 0, 2] {
        reordered.extend(chunk(n));
    }
    for (label, bytes) in [
        ("at a chunk boundary", at_boundary),
        ("mid chunk", mid_chunk),
        ("to the header", header_only),
        ("extended", extended),
        ("reordered", reordered),
    ] {
        fs::write(&path, &bytes).unwrap();
        assert_eq!(
            store.read_to_vec("doc", &seal.key),
            Err(FileStoreError::Corrupt),
            "{label}"
        );
    }
}

#[test]
fn a_file_from_a_newer_format_is_refused_by_version_not_as_damage() {
    let (dir, store) = store();
    let seal = store.write_bytes("doc", b"contents").unwrap();
    let path = only_file(&dir);
    let mut bytes = fs::read(&path).unwrap();
    bytes[4] = bytes[4].wrapping_add(1);
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        store.read_to_vec("doc", &seal.key),
        Err(FileStoreError::TooNew { found, supported }) if found > supported
    ));
}

#[test]
fn names_that_could_leave_the_store_are_refused_and_write_nothing() {
    let (dir, store) = store();
    for name in ["", "../escape", "a/b", "a.b", "..", "with space", &"x".repeat(65)] {
        assert_eq!(
            store.write_bytes(name, b"x").err(),
            Some(FileStoreError::InvalidName),
            "{name:?}"
        );
    }
    assert!(entries(&dir.path().join("files")).is_empty());
    assert_eq!(entries(dir.path()).len(), 1);
}

#[test]
fn an_existing_file_is_never_replaced() {
    let (_dir, store) = store();
    let seal = store.write_bytes("doc", b"first").unwrap();
    assert_eq!(
        store.write_bytes("doc", b"second").err(),
        Some(FileStoreError::AlreadyExists)
    );
    assert_eq!(store.read_to_vec("doc", &seal.key).unwrap(), b"first");
}

#[test]
fn a_cancelled_write_leaves_no_file_behind() {
    let (dir, store) = store();
    let registry = JobRegistry::new();
    let canceller = registry.clone();
    let job = registry.begin(Arc::new(move |progress: Progress| {
        if progress.done >= 2 * CHUNK as u64 {
            canceller.cancel(progress.job);
        }
    }));
    let plain = pattern(8 * CHUNK);
    let result = store.write("doc", plain.as_slice(), Some(plain.len() as u64), &job.context());
    assert_eq!(result.err(), Some(FileStoreError::Cancelled));
    assert!(!store.contains("doc").unwrap());
    assert!(entries(&dir.path().join("files")).is_empty());
}

#[test]
fn contents_over_the_size_limit_are_refused_and_leave_no_file() {
    let (dir, store) = store();
    let store = store.with_size_limit(CHUNK as u64);
    assert!(store.write_bytes("small", &pattern(CHUNK)).is_ok());
    assert!(matches!(
        store.write_bytes("big", &pattern(CHUNK + 1)),
        Err(FileStoreError::TooLarge { .. })
    ));
    assert!(!store.contains("big").unwrap());
    assert_eq!(entries(&dir.path().join("files")).len(), 1);
}

#[test]
fn decrypting_to_a_sink_reports_progress_up_to_the_full_size() {
    let (_dir, store) = store();
    let plain = pattern(5 * CHUNK + 3);
    let seal = store.write_bytes("doc", &plain).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let job = JobRegistry::new().begin(Arc::new(move |progress: Progress| {
        record.lock().unwrap().push(progress)
    }));
    let mut out = Vec::new();
    let written = store.decrypt_to("doc", &seal.key, &mut out, &job.context()).unwrap();
    assert_eq!(out, plain);
    assert_eq!(written, plain.len() as u64);
    let seen = seen.lock().unwrap();
    assert!(seen.iter().all(|progress| progress.total == Some(plain.len() as u64)));
    assert!(seen.last().unwrap().is_complete());
}

#[test]
fn removing_a_file_makes_it_unreadable_and_is_idempotent() {
    let (_dir, store) = store();
    let seal = store.write_bytes("doc", b"gone").unwrap();
    assert!(store.remove("doc").unwrap());
    assert!(!store.remove("doc").unwrap());
    assert_eq!(store.read_to_vec("doc", &seal.key), Err(FileStoreError::NotFound));
}

#[test]
fn a_stored_key_restored_from_its_bytes_still_opens_the_file() {
    let (_dir, store) = store();
    let seal = store.write_bytes("doc", b"kept").unwrap();
    let restored = FileKey::from_bytes(seal.key.as_bytes()).unwrap();
    assert_eq!(store.read_to_vec("doc", &restored).unwrap(), b"kept");
    assert_eq!(FileKey::from_bytes(&[0; 31]).err(), Some(FileStoreError::InvalidKey));
}
