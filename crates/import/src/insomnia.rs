//! Insomnia v4 (JSON) and v5 (YAML) exports.

use crate::{ImportError, Imported};

pub fn parse(_bytes: &[u8]) -> Result<Imported, ImportError> {
    Ok(Imported::default())
}
