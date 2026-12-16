//! Syntax check of a test script without running it.
#![expect(
    unused_variables,
    reason = "skeleton: the body comes with the implementation"
)]

use crate::ScriptError;

/// Longest script [`check`] accepts, in bytes.
pub const CHECK_LIMIT: usize = 65_536;

/// Compiles `code` as a function body in a fresh context without calling it; a
/// syntax error or a script over [`CHECK_LIMIT`] is a `script.error` of owner `check`.
pub fn check(code: &str) -> Result<(), ScriptError> {
    todo!()
}

#[cfg(test)]
mod tests;
