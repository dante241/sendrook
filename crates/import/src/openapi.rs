//! OpenAPI 3.0/3.1 documents (JSON or YAML).

use crate::{ImportError, Imported};

pub fn parse(_bytes: &[u8]) -> Result<Imported, ImportError> {
    Ok(Imported::default())
}
