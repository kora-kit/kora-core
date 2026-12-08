use sha2::{Digest, Sha256};

use crate::StorageError;

#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct SchemaSet {
    pub namespace: &'static str,
    pub migrations: &'static [Migration],
    pub lock: &'static str,
}

pub const CORE_SCHEMA: SchemaSet = SchemaSet {
    namespace: "core",
    migrations: &[Migration {
        version: 1,
        name: "settings",
        sql: include_str!("../migrations/core/0001_settings.sql"),
    }],
    lock: include_str!("../migrations/core/schema.lock"),
};

pub fn migration_hash(sql: &str) -> String {
    hex::encode(Sha256::digest(sql.as_bytes()))
}

impl SchemaSet {
    pub fn latest_version(&self) -> u32 {
        self.migrations.last().map_or(0, |m| m.version)
    }

    pub fn verify(&self) -> Result<(), StorageError> {
        let locked = self.locked_hashes()?;
        let error = |version, reason| StorageError::SchemaLock {
            namespace: self.namespace,
            version,
            reason,
        };
        for (index, migration) in self.migrations.iter().enumerate() {
            let expected = u32::try_from(index + 1).map_err(|_| error(migration.version, "too many migrations"))?;
            if migration.version != expected {
                return Err(error(migration.version, "versions must run 1, 2, 3 … with no gaps"));
            }
            match locked.iter().find(|(version, _)| *version == migration.version) {
                None => return Err(error(migration.version, "missing from schema.lock")),
                Some((_, hash)) if *hash != migration_hash(migration.sql) => {
                    return Err(error(migration.version, "SQL changed since it was locked"));
                }
                Some(_) => {}
            }
        }
        if let Some((version, _)) = locked.iter().find(|(version, _)| *version > self.latest_version()) {
            return Err(error(*version, "locked but missing from the code"));
        }
        Ok(())
    }

    fn locked_hashes(&self) -> Result<Vec<(u32, String)>, StorageError> {
        self.lock
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let mut parts = line.split_whitespace();
                let version = parts.next().and_then(|v| v.parse::<u32>().ok());
                let hash = parts.next();
                match (version, hash, parts.next()) {
                    (Some(version), Some(hash), None) => Ok((version, hash.to_ascii_lowercase())),
                    _ => Err(StorageError::SchemaLock {
                        namespace: self.namespace,
                        version: 0,
                        reason: "schema.lock lines must be `<version> <sha256>`",
                    }),
                }
            })
            .collect()
    }
}
