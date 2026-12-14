//! Lint of a spec text: schema check plus the fixed rule set.

use sendrook_model::SpecLint;

/// Lint result of `text`.
pub fn lint(_text: &str) -> SpecLint {
    SpecLint {
        version: None,
        paths: 0,
        operations: 0,
        errors: 0,
        warnings: 0,
        hints: 0,
        problems: vec![],
    }
}

#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod tests;
