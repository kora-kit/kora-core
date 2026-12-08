use std::collections::BTreeSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::{SchemaSet, StorageError, StorageKey, migration_hash};

const MIGRATIONS_TABLE: &str = "CREATE TABLE IF NOT EXISTS brick_schema_migrations (
    namespace TEXT NOT NULL,
    version INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    applied_at INTEGER NOT NULL,
    PRIMARY KEY (namespace, version)
) STRICT;";

pub struct Store {
    connection: Connection,
}

impl Store {
    pub fn open(path: &Path, key: &StorageKey, schemas: &[SchemaSet]) -> Result<Self, StorageError> {
        let connection = Connection::open(path)?;
        Self::unlock(connection, key, schemas)
    }

    pub fn open_in_memory(key: &StorageKey, schemas: &[SchemaSet]) -> Result<Self, StorageError> {
        let connection = Connection::open_in_memory()?;
        Self::unlock(connection, key, schemas)
    }

    fn unlock(connection: Connection, key: &StorageKey, schemas: &[SchemaSet]) -> Result<Self, StorageError> {
        let mut namespaces = BTreeSet::new();
        for schema in schemas {
            if !namespaces.insert(schema.namespace) {
                return Err(StorageError::DuplicateNamespace {
                    namespace: schema.namespace,
                });
            }
            schema.verify()?;
        }
        let cipher: Option<String> = connection
            .query_row("PRAGMA cipher_version;", [], |row| row.get(0))
            .optional()?;
        if cipher.is_none() {
            return Err(StorageError::EncryptionUnavailable);
        }
        connection.execute_batch(&key.pragma())?;
        connection.query_row("SELECT count(*) FROM sqlite_master;", [], |row| row.get::<_, i64>(0))?;
        connection.execute_batch("PRAGMA foreign_keys = ON;")?;
        let mut store = Self { connection };
        store.migrate(schemas)?;
        Ok(store)
    }

    fn migrate(&mut self, schemas: &[SchemaSet]) -> Result<(), StorageError> {
        let tx = self.connection.transaction()?;
        tx.execute_batch(MIGRATIONS_TABLE)?;
        for schema in schemas {
            apply_schema(&tx, schema)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn applied_version(&self, namespace: &str) -> Result<u32, StorageError> {
        let version: Option<u32> = self.connection.query_row(
            "SELECT max(version) FROM brick_schema_migrations WHERE namespace = ?1;",
            params![namespace],
            |row| row.get(0),
        )?;
        Ok(version.unwrap_or(0))
    }

    pub fn setting(&self, key: &str) -> Result<Option<Vec<u8>>, StorageError> {
        Ok(self
            .connection
            .query_row(
                "SELECT value FROM brick_settings WHERE key = ?1;",
                params![key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn put_setting(&self, key: &str, value: &[u8]) -> Result<(), StorageError> {
        self.connection.execute(
            "INSERT INTO brick_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at;",
            params![key, value, now()],
        )?;
        Ok(())
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn transaction<T>(
        &mut self,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        let tx = self.connection.transaction()?;
        let value = work(&tx)?;
        tx.commit()?;
        Ok(value)
    }
}

fn apply_schema(tx: &Transaction<'_>, schema: &SchemaSet) -> Result<(), StorageError> {
    let mut statement =
        tx.prepare("SELECT version, sha256 FROM brick_schema_migrations WHERE namespace = ?1 ORDER BY version;")?;
    let applied = statement
        .query_map(params![schema.namespace], |row| {
            Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(statement);
    let code = schema.latest_version();
    for (version, hash) in &applied {
        match schema.migrations.iter().find(|m| m.version == *version) {
            None => {
                return Err(StorageError::DatabaseNewer {
                    namespace: schema.namespace,
                    database: applied.last().map_or(*version, |(v, _)| *v),
                    code,
                });
            }
            Some(migration) if migration_hash(migration.sql) != *hash => {
                return Err(StorageError::AppliedMigrationChanged {
                    namespace: schema.namespace,
                    version: *version,
                });
            }
            Some(_) => {}
        }
    }
    for migration in schema
        .migrations
        .iter()
        .filter(|m| !applied.iter().any(|(version, _)| *version == m.version))
    {
        tx.execute_batch(migration.sql)?;
        tx.execute(
            "INSERT INTO brick_schema_migrations (namespace, version, sha256, applied_at) VALUES (?1, ?2, ?3, ?4);",
            params![
                schema.namespace,
                migration.version,
                migration_hash(migration.sql),
                now()
            ],
        )?;
    }
    Ok(())
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}
