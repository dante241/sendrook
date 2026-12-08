//! Telling the format of import bytes from their content.

use crate::{ImportError, ImportFormat};

/// The format of `bytes`, judged by content; `file_name` only breaks ties.
pub fn detect(_bytes: &[u8], _file_name: &str) -> Result<ImportFormat, ImportError> {
    Err(ImportError::UnknownFormat)
}
