mod error;
#[cfg(feature = "files")]
pub mod files;
mod key;
mod schema;
mod store;

pub use error::StorageError;
pub use key::StorageKey;
pub use rusqlite as sql;
pub use schema::{CORE_SCHEMA, Migration, SchemaSet, migration_hash};
pub use store::Store;
