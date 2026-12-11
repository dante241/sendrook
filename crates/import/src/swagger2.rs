//! Swagger 2.0 documents.

use crate::{ImportError, Imported};

/// `bytes` as a Swagger 2.0 document (JSON or YAML).
pub fn parse(_bytes: &[u8]) -> Result<Imported, ImportError> {
    Err(ImportError::UnknownFormat)
}
