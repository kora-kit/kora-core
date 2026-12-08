use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum FileStoreError {
    #[error("file names are 1 to 64 ASCII letters, digits or hyphens")]
    InvalidName,
    #[error("a file key must be 32 bytes")]
    InvalidKey,
    #[error("no stored file has this name")]
    NotFound,
    #[error("a stored file with this name already exists")]
    AlreadyExists,
    #[error("the stored file is damaged, truncated or was sealed with another key")]
    Corrupt,
    #[error(
        "this file uses format {found}, written by a newer Brick engine; this engine reads up to format {supported}"
    )]
    TooNew { found: u8, supported: u8 },
    #[error("the file is larger than {limit} bytes")]
    TooLarge { limit: u64 },
    #[error("the operation was cancelled")]
    Cancelled,
    #[error("the system random source failed")]
    Randomness,
    #[error("file storage error: {0}")]
    Io(String),
}

impl From<std::io::Error> for FileStoreError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::NotFound => Self::NotFound,
            std::io::ErrorKind::AlreadyExists => Self::AlreadyExists,
            _ => match error.downcast::<FileStoreError>() {
                Ok(inner) => inner,
                Err(error) => Self::Io(error.kind().to_string()),
            },
        }
    }
}

impl From<FileStoreError> for std::io::Error {
    fn from(error: FileStoreError) -> Self {
        std::io::Error::other(error)
    }
}
