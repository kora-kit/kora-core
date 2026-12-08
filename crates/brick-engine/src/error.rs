use brick_command::CommandError;
use brick_storage::StorageError;
use thiserror::Error;

use crate::ExportError;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum EngineError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Command(#[from] CommandError),
    #[error(transparent)]
    Export(#[from] ExportError),
    #[cfg(feature = "files")]
    #[error(transparent)]
    Files(#[from] brick_storage::files::FileStoreError),
    #[error("the store is unavailable after an earlier failure")]
    StoreUnavailable,
}

impl EngineError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Storage(StorageError::InvalidKey) => "storage.invalid_key",
            Self::Storage(StorageError::WrongKeyOrNotEncrypted) => "storage.wrong_key",
            Self::Storage(StorageError::EncryptionUnavailable) => "storage.no_encryption",
            Self::Storage(StorageError::DuplicateNamespace { .. }) => "storage.duplicate_schema",
            Self::Storage(StorageError::SchemaLock { .. }) => "storage.schema_lock",
            Self::Storage(StorageError::DatabaseNewer { .. }) => "storage.database_newer",
            Self::Storage(StorageError::AppliedMigrationChanged { .. }) => "storage.migration_changed",
            Self::Storage(StorageError::Sqlite(_)) => "storage.sqlite",
            Self::Storage(_) => "storage.other",
            Self::Command(CommandError::NoHandler(_)) => "command.no_handler",
            Self::Command(CommandError::AlreadyRegistered(_)) => "command.already_registered",
            Self::Command(CommandError::InvalidInput { .. }) => "command.invalid_input",
            Self::Command(CommandError::Unsupported { .. }) => "command.unsupported",
            Self::Command(CommandError::Failed { .. }) => "command.failed",
            Self::Command(CommandError::Cancelled(_)) => "command.cancelled",
            Self::Command(_) => "command.other",
            Self::Export(ExportError::TooNew { .. }) => "export.too_new",
            Self::Export(ExportError::NonFinite { .. }) => "export.non_finite",
            Self::Export(ExportError::Malformed(_)) => "export.malformed",
            Self::StoreUnavailable => "engine.store_unavailable",
            #[cfg(feature = "files")]
            Self::Files(error) => files_code(error),
        }
    }
}

#[cfg(feature = "files")]
fn files_code(error: &brick_storage::files::FileStoreError) -> &'static str {
    use brick_storage::files::FileStoreError;
    match error {
        FileStoreError::InvalidName => "files.invalid_name",
        FileStoreError::InvalidKey => "files.invalid_key",
        FileStoreError::NotFound => "files.not_found",
        FileStoreError::AlreadyExists => "files.already_exists",
        FileStoreError::Corrupt => "files.corrupt",
        FileStoreError::TooNew { .. } => "files.too_new",
        FileStoreError::TooLarge { .. } => "files.too_large",
        FileStoreError::Cancelled => "files.cancelled",
        FileStoreError::Randomness => "files.randomness",
        FileStoreError::Io(_) => "files.io",
        _ => "files.other",
    }
}
