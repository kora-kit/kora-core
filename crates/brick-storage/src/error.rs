use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum StorageError {
    #[error("the storage key must be 32 bytes")]
    InvalidKey,
    #[error("the database could not be opened with this key, or it is not an encrypted Brick database")]
    WrongKeyOrNotEncrypted,
    #[error("the SQLite build has no encryption support")]
    EncryptionUnavailable,
    #[error("schema `{namespace}` is registered twice")]
    DuplicateNamespace { namespace: &'static str },
    #[error("schema `{namespace}` migration {version} does not match its lock: {reason}")]
    SchemaLock {
        namespace: &'static str,
        version: u32,
        reason: &'static str,
    },
    #[error("schema `{namespace}` in the database is at version {database}, newer than this app's {code}")]
    DatabaseNewer {
        namespace: &'static str,
        database: u32,
        code: u32,
    },
    #[error("schema `{namespace}` migration {version} was applied with different SQL")]
    AppliedMigrationChanged { namespace: &'static str, version: u32 },
    #[error("storage error: {0}")]
    Sqlite(String),
}

impl From<rusqlite::Error> for StorageError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(rusqlite::ErrorCode::NotADatabase) => Self::WrongKeyOrNotEncrypted,
            _ => Self::Sqlite(error.to_string()),
        }
    }
}
