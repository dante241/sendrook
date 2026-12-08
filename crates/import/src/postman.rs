//! Postman v2.1 collections, environments and globals.

use crate::{ImportError, Imported};

/// A Postman v2.1 collection.
pub fn parse(_bytes: &[u8]) -> Result<Imported, ImportError> {
    Ok(Imported::default())
}

/// A Postman environment or globals export.
pub fn parse_environment(_bytes: &[u8]) -> Result<Imported, ImportError> {
    Ok(Imported::default())
}
