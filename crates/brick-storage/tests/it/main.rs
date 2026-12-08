#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

mod files;

use brick_storage::{CORE_SCHEMA, Migration, SchemaSet, StorageError, StorageKey, Store, migration_hash};

fn key(byte: u8) -> StorageKey {
    StorageKey::from_bytes(&[byte; 32]).unwrap()
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn notes(migrations: &'static [Migration]) -> SchemaSet {
    let lock = migrations
        .iter()
        .map(|m| format!("{} {}\n", m.version, migration_hash(m.sql)))
        .collect::<String>();
    SchemaSet {
        namespace: "notes",
        migrations,
        lock: leak(lock),
    }
}

const NOTES_V1: Migration = Migration {
    version: 1,
    name: "notes",
    sql: "CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL) STRICT;",
};

const NOTES_V2: Migration = Migration {
    version: 2,
    name: "note_titles",
    sql: "ALTER TABLE notes ADD COLUMN title TEXT;",
};

fn open(path: &Path, k: u8, schemas: &[SchemaSet]) -> Result<Store, StorageError> {
    Store::open(path, &key(k), schemas)
}

#[test]
fn core_schema_matches_its_human_lock() {
    CORE_SCHEMA.verify().unwrap();
}

#[test]
fn settings_survive_reopening_with_the_same_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("brick.db");
    open(&path, 7, &[CORE_SCHEMA])
        .unwrap()
        .put_setting("theme", b"dark")
        .unwrap();
    let store = open(&path, 7, &[CORE_SCHEMA]).unwrap();
    assert_eq!(store.setting("theme").unwrap().as_deref(), Some(&b"dark"[..]));
}

#[test]
fn the_file_on_disk_is_encrypted_and_a_wrong_key_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("brick.db");
    let marker = b"plaintext-marker-should-not-appear";
    open(&path, 7, &[CORE_SCHEMA])
        .unwrap()
        .put_setting("secret", marker)
        .unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.windows(marker.len()).any(|w| w == marker));
    assert!(!bytes.starts_with(b"SQLite format 3"));
    assert_eq!(
        open(&path, 8, &[CORE_SCHEMA]).err(),
        Some(StorageError::WrongKeyOrNotEncrypted)
    );
}

#[test]
fn sql_that_differs_from_its_lock_refuses_to_open_and_applies_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("brick.db");
    let mut tampered = notes(&[NOTES_V1]);
    tampered.migrations = &[Migration {
        sql: "CREATE TABLE notes (id INTEGER PRIMARY KEY) STRICT;",
        ..NOTES_V1
    }];
    assert!(matches!(
        open(&path, 7, &[CORE_SCHEMA, tampered]),
        Err(StorageError::SchemaLock {
            namespace: "notes",
            version: 1,
            ..
        })
    ));
    let store = open(&path, 7, &[CORE_SCHEMA]).unwrap();
    assert_eq!(store.applied_version("core").unwrap(), 1);
}

#[test]
fn reopening_applies_only_the_new_migrations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("brick.db");
    let store = open(&path, 7, &[CORE_SCHEMA, notes(&[NOTES_V1])]).unwrap();
    store
        .connection()
        .execute("INSERT INTO notes (body) VALUES ('kept');", [])
        .unwrap();
    drop(store);
    let store = open(&path, 7, &[CORE_SCHEMA, notes(&[NOTES_V1, NOTES_V2])]).unwrap();
    assert_eq!(store.applied_version("notes").unwrap(), 2);
    let body: String = store
        .connection()
        .query_row("SELECT body FROM notes WHERE title IS NULL;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(body, "kept");
}

#[test]
fn a_database_newer_than_the_code_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("brick.db");
    drop(open(&path, 7, &[notes(&[NOTES_V1, NOTES_V2])]).unwrap());
    assert_eq!(
        open(&path, 7, &[notes(&[NOTES_V1])]).err(),
        Some(StorageError::DatabaseNewer {
            namespace: "notes",
            database: 2,
            code: 1
        })
    );
}

#[test]
fn a_migration_rewritten_after_it_was_applied_is_refused_even_if_relocked() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("brick.db");
    drop(open(&path, 7, &[notes(&[NOTES_V1])]).unwrap());
    let rewritten: &'static [Migration] = Box::leak(Box::new([Migration {
        sql: "CREATE TABLE notes (id INTEGER PRIMARY KEY, body BLOB) STRICT;",
        ..NOTES_V1
    }]));
    assert_eq!(
        open(&path, 7, &[notes(rewritten)]).err(),
        Some(StorageError::AppliedMigrationChanged {
            namespace: "notes",
            version: 1
        })
    );
}

#[test]
fn a_namespace_registered_twice_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        open(&dir.path().join("brick.db"), 7, &[CORE_SCHEMA, CORE_SCHEMA]).err(),
        Some(StorageError::DuplicateNamespace { namespace: "core" })
    );
}
