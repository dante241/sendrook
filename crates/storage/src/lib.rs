//! Request history kept in SQLite, searchable by full text, the secret store ports,
//! the saved cookie jars and the data folder move.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod cookies;
pub mod data_dir;
mod history;
mod history_store;
mod runs;
mod schema;
mod secrets;

use std::path::PathBuf;

pub use cookies::{CookieFiles, DirCookieFiles};
pub use data_dir::{DataDirFs, MoveStep};
pub use history::{History, NewEntry, StoredBody};
pub use history_store::HistoryStore;
pub use runs::{NewRun, RUN_KEEP_DAYS, RUN_KEEP_PER_GROUP};
pub use secrets::{
    MemoryStore, OneStore, SecretError, SecretStore, SecretStores, UnavailableStore, secret_key,
};

/// Schema version of the history database (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i64 = schema::VERSION;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("history database cannot be opened: {reason}")]
    Unavailable { reason: String },
    #[error("history database version {found} is newer than the known version {known}")]
    TooNew { found: i64, known: i64 },
    #[error("history database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("history entry cannot be encoded: {0}")]
    Encode(#[from] serde_json::Error),
    #[error("path is not valid UTF-8: {}", path.display())]
    Path { path: PathBuf },
}

impl StoreError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unavailable { .. } => "history.unavailable",
            Self::TooNew { .. } => "history.too_new",
            Self::Sqlite(_) | Self::Encode(_) | Self::Path { .. } => "history.io",
        }
    }
}
