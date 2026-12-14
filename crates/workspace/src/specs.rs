//! Raw OpenAPI spec files under `specs/` (not part of the model).

use std::path::Path;

use crate::WorkspaceError;

pub const SPECS_DIR: &str = "specs";
/// Largest spec file read as text.
pub const SPEC_FILE_LIMIT: u64 = 50 * 1024 * 1024;

/// A spec file: `path` relative to the root (`specs/…`, `/`-separated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecFile {
    pub path: String,
    pub bytes: u64,
}

/// Every `yaml`/`yml`/`json` file under `specs/`, sorted by `path`.
pub fn list_specs(_root: &Path) -> Result<Vec<SpecFile>, WorkspaceError> {
    Ok(vec![])
}

/// Text and revision of the spec at `path`.
pub fn read_spec(_root: &Path, path: &str) -> Result<(String, String), WorkspaceError> {
    Err(WorkspaceError::SpecNotFound { path: path.into() })
}

/// Writes `text` atomically when the file still has revision `expected`; the new revision.
pub fn write_spec(
    _root: &Path,
    path: &str,
    _text: &str,
    _expected: Option<&str>,
) -> Result<String, WorkspaceError> {
    Err(WorkspaceError::SpecNotFound { path: path.into() })
}

/// Creates `specs/<slug of name>.yaml` (`-2`… when taken) with `text`; its path.
pub fn create_spec(_root: &Path, name: &str, _text: &str) -> Result<String, WorkspaceError> {
    Err(WorkspaceError::SpecPathInvalid { path: name.into() })
}

/// Renames the spec at `path` to `name`, keeping its extension; the new path.
pub fn rename_spec(_root: &Path, path: &str, _name: &str) -> Result<String, WorkspaceError> {
    Err(WorkspaceError::SpecNotFound { path: path.into() })
}

/// Moves the spec at `path` to the trash.
pub fn trash_spec(_root: &Path, path: &str) -> Result<(), WorkspaceError> {
    Err(WorkspaceError::SpecNotFound { path: path.into() })
}

/// Revision of spec bytes: 16 hex digits, in memory only.
pub fn spec_revision(_bytes: &[u8]) -> String {
    String::new()
}

#[cfg(test)]
mod tests;
