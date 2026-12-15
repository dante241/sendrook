//! Reading and checking theme files, and writing them back normalized.

use sendrook_model::{Diagnostic, ThemeDef};

use crate::EngineError;

/// The theme in `bytes` (a theme file) and the warnings of what was dropped from it.
pub fn parse_theme(bytes: &[u8]) -> Result<(ThemeDef, Vec<Diagnostic>), EngineError> {
    let _ = bytes;
    todo!()
}

/// `def` as a theme file: pretty JSON, keys in file order, colours sorted, ending in `\n`.
pub fn normalized_json(def: &ThemeDef) -> String {
    let _ = def;
    todo!()
}

#[cfg(test)]
mod tests;
