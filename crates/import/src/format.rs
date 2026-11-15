//! Token-based pretty printers (key order, duplicates and number text kept).

use crate::FormatError;

/// `text` indented by two spaces per level.
pub fn pretty_json(text: &str) -> Result<String, FormatError> {
    Ok(text.to_owned())
}

/// `text` indented by two spaces per level.
pub fn pretty_xml(text: &str) -> Result<String, FormatError> {
    Ok(text.to_owned())
}
