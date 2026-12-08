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
        }
    }
}
