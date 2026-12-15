//! Request templates and snippets under `templates/` (not part of the model).

use std::path::Path;

use sendrook_model::{Diagnostic, TemplateContent};

use crate::{TrashBin, WorkspaceError};

pub const TEMPLATES_DIR: &str = "templates";
/// Extension of a request template file (a request, as in a collection).
pub const REQUEST_TEMPLATE_EXT: &str = ".req.yaml";
/// Extension of a snippet file.
pub const SNIPPET_EXT: &str = ".snippet.yaml";

/// Whether the workspace path `path` (`/`-separated) names a template file:
/// `templates/<name>.req.yaml` or `templates/<name>.snippet.yaml`, directly in
/// `templates/` and not hidden. The one rule of listing and of the watcher.
pub fn is_template_file(path: &str) -> bool {
    let Some(file) = path
        .strip_prefix(TEMPLATES_DIR)
        .and_then(|r| r.strip_prefix('/'))
    else {
        return false;
    };
    if file.contains('/') || file.starts_with('.') {
        return false;
    }
    [REQUEST_TEMPLATE_EXT, SNIPPET_EXT]
        .iter()
        .any(|ext| file.strip_suffix(ext).is_some_and(|stem| !stem.is_empty()))
}

/// Templates by path (`templates/…`).
pub type TemplateFiles = Vec<(String, TemplateContent)>;

/// Every template under `templates/` by path, sorted by path; a file that does not
/// read is skipped with a `request_template.parse` warning.
pub fn list_templates(root: &Path) -> Result<(TemplateFiles, Vec<Diagnostic>), WorkspaceError> {
    let _ = root;
    todo!()
}

/// The template at `path`.
pub fn read_template(root: &Path, path: &str) -> Result<TemplateContent, WorkspaceError> {
    let _ = (root, path);
    todo!()
}

/// Writes `content` as the template named `name`; returns its path.
pub fn write_template(
    root: &Path,
    name: &str,
    content: &TemplateContent,
    replace: bool,
) -> Result<String, WorkspaceError> {
    let _ = (root, name, content, replace);
    todo!()
}

/// Renames the template at `path` to `name`; returns its new path.
pub fn rename_template(root: &Path, path: &str, name: &str) -> Result<String, WorkspaceError> {
    let _ = (root, path, name);
    todo!()
}

/// Moves the template at `path` to `bin` (deleted when there is none).
pub fn trash_template(
    root: &Path,
    path: &str,
    bin: Option<&dyn TrashBin>,
) -> Result<(), WorkspaceError> {
    let _ = (root, path, bin);
    todo!()
}

/// Revision of template bytes, as [`crate::spec_revision`].
pub fn template_revision(bytes: &[u8]) -> String {
    let _ = bytes;
    todo!()
}

#[cfg(test)]
mod tests;
