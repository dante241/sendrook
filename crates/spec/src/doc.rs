//! Docs preview of a spec.

use sendrook_model::SpecDoc;

use crate::SpecError;

/// Docs preview of `text`.
pub fn doc(_text: &str) -> Result<SpecDoc, SpecError> {
    Err(SpecError::NotOpenapi)
}

#[cfg(test)]
mod tests;
