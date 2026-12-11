//! HAR 1.2 captures: one collection named `name`.

use crate::{ImportError, Imported};

/// `bytes` as a HAR capture, its collection named `name`.
pub fn parse(_bytes: &[u8], _name: &str) -> Result<Imported, ImportError> {
    Err(ImportError::UnknownFormat)
}
