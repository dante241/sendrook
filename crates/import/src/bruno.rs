//! Bruno `.bru` request files and Bruno collection folders.

use crate::{ImportError, Imported};

/// A single `.bru` request file: one collection named after `meta.name`.
pub fn parse(_bytes: &[u8]) -> Result<Imported, ImportError> {
    Err(ImportError::UnknownFormat)
}

/// A Bruno collection folder as `(relative path, bytes)` pairs, `/`-separated,
/// including `bruno.json`.
pub fn parse_collection(_files: &[(String, Vec<u8>)]) -> Result<Imported, ImportError> {
    Err(ImportError::UnknownFormat)
}
