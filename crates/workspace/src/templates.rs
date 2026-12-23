//! Request templates and snippets under `templates/` (not part of the model).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sendrook_model::{Diagnostic, TemplateContent, from_yaml, to_yaml};

use crate::slug::slugify;
use crate::{
    TrashBin, WorkspaceError, drop_files, fingerprint, io_err, remove_files, write_atomic,
};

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
/// read is skipped with a `request_template.parse` warning. Nothing is listed
/// when `templates/` leaves the root, and a file symlinked out of it is skipped.
pub fn list_templates(root: &Path) -> Result<(TemplateFiles, Vec<Diagnostic>), WorkspaceError> {
    let dir = root.join(TEMPLATES_DIR);
    if !dir.is_dir() {
        return Ok((vec![], vec![]));
    }
    let canon_root = dunce::canonicalize(root).map_err(|e| io_err(root, e))?;
    if !dunce::canonicalize(&dir).is_ok_and(|d| d.starts_with(&canon_root)) {
        return Ok((vec![], vec![]));
    }
    let mut items = vec![];
    let mut warnings = vec![];
    for entry in fs::read_dir(&dir).map_err(|e| io_err(&dir, e))? {
        let entry = entry.map_err(|e| io_err(&dir, e))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let rel = format!("{TEMPLATES_DIR}/{name}");
        if !is_template_file(&rel) {
            continue;
        }
        let path = entry.path();
        // Follows a symlink to a file inside the root; anything else is skipped.
        if !dunce::canonicalize(&path).is_ok_and(|p| p.starts_with(&canon_root) && p.is_file()) {
            continue;
        }
        match parse(&rel, &fs::read(&path).map_err(|e| io_err(&path, e))?) {
            Ok(content) => items.push((rel, content)),
            Err(e) => {
                warnings.push(Diagnostic::new(e.code(), e.to_string()).arg("path", rel.as_str()))
            }
        }
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    warnings.sort_by(|a, b| a.args.cmp(&b.args));
    Ok((items, warnings))
}

/// The template at `path`.
pub fn read_template(root: &Path, path: &str) -> Result<TemplateContent, WorkspaceError> {
    let real = resolve(root, path)?;
    parse(path, &fs::read(&real).map_err(|e| io_err(&real, e))?)
}

/// Writes `content` as the template named `name` (the name inside the file
/// becomes `name`) at `templates/<slug of name>.req.yaml|.snippet.yaml`;
/// returns its path. An existing file there is replaced only with `replace`.
pub fn write_template(
    root: &Path,
    name: &str,
    content: &TemplateContent,
    replace: bool,
) -> Result<String, WorkspaceError> {
    let file = format!("{}{}", name_slug(name)?, ext_of(content));
    let path = format!("{TEMPLATES_DIR}/{file}");
    let dir = real_dir(root, &path)?;
    let target = dir.join(&file);
    if !replace && target.symlink_metadata().is_ok() {
        return Err(WorkspaceError::TemplateExists { name: name.into() });
    }
    write_atomic(&target, &to_bytes(&target, named(content.clone(), name))?)?;
    Ok(path)
}

/// Renames the template at `path` to `name`: the file moves to the slug of
/// `name` and the name inside it changes; returns its new path.
pub fn rename_template(root: &Path, path: &str, name: &str) -> Result<String, WorkspaceError> {
    let slug = name_slug(name)?;
    let real = resolve(root, path)?;
    let content = parse(path, &fs::read(&real).map_err(|e| io_err(&real, e))?)?;
    let target = format!("{TEMPLATES_DIR}/{slug}{}", ext_of(&content));
    let to = root.join(&target);
    if target != path && to.symlink_metadata().is_ok() {
        return Err(WorkspaceError::TemplateExists { name: name.into() });
    }
    write_atomic(&to, &to_bytes(&to, named(content, name))?)?;
    if target != path {
        remove_files(&[root.join(path)])?;
    }
    Ok(target)
}

/// Moves the template at `path` to `bin` (deleted when there is none); a
/// symlink goes itself, its target stays.
pub fn trash_template(
    root: &Path,
    path: &str,
    bin: Option<&dyn TrashBin>,
) -> Result<(), WorkspaceError> {
    resolve(root, path)?;
    let file = root.join(path);
    if !file.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
        drop_files(&[file], bin)?;
        return Ok(());
    }
    // Per `TrashBin`, a link the bin leaves behind is deleted here.
    let links = [file];
    if bin.is_none_or(|b| b.trash(&links).is_err()) {
        remove_files(&links)?;
    }
    Ok(())
}

/// Revision of template bytes, as [`crate::spec_revision`].
pub fn template_revision(bytes: &[u8]) -> String {
    format!("{:016x}", fingerprint(bytes))
}

fn ext_of(content: &TemplateContent) -> &'static str {
    match content {
        TemplateContent::Request { .. } => REQUEST_TEMPLATE_EXT,
        TemplateContent::Snippet { .. } => SNIPPET_EXT,
    }
}

fn named(mut content: TemplateContent, name: &str) -> TemplateContent {
    match &mut content {
        TemplateContent::Request { request } => request.name = name.into(),
        TemplateContent::Snippet { snippet } => snippet.name = name.into(),
    }
    content
}

fn to_bytes(file: &Path, content: TemplateContent) -> Result<Vec<u8>, WorkspaceError> {
    let text = match &content {
        TemplateContent::Request { request } => to_yaml(request),
        TemplateContent::Snippet { snippet } => to_yaml(snippet),
    };
    text.map(String::into_bytes)
        .map_err(|e| WorkspaceError::Serialize {
            path: file.to_path_buf(),
            message: e.to_string(),
        })
}

/// The template file `path` holds, by its extension.
fn parse(path: &str, bytes: &[u8]) -> Result<TemplateContent, WorkspaceError> {
    let invalid = || WorkspaceError::TemplateParse { path: path.into() };
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    if path.ends_with(SNIPPET_EXT) {
        from_yaml(text)
            .map(|snippet| TemplateContent::Snippet { snippet })
            .map_err(|_| invalid())
    } else {
        from_yaml(text)
            .map(|request| TemplateContent::Request { request })
            .map_err(|_| invalid())
    }
}

/// The real path of the template file at `path`, resolved through symlinks to
/// a file inside the root (AR-86).
fn resolve(root: &Path, path: &str) -> Result<PathBuf, WorkspaceError> {
    let invalid = || WorkspaceError::TemplatePathInvalid { path: path.into() };
    let missing = || WorkspaceError::TemplateNotFound { path: path.into() };
    if !is_template_file(path) || path.contains('\\') {
        return Err(invalid());
    }
    let canon_root = dunce::canonicalize(root).map_err(|e| io_err(root, e))?;
    let dir = root.join(TEMPLATES_DIR);
    match dunce::canonicalize(&dir) {
        Ok(d) if d.starts_with(&canon_root) => {}
        Ok(_) => return Err(invalid()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(missing()),
        Err(e) => return Err(io_err(&dir, e)),
    }
    let full = root.join(path);
    let real = match dunce::canonicalize(&full) {
        Ok(p) => p,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(missing()),
        Err(e) => return Err(io_err(&full, e)),
    };
    if !real.starts_with(&canon_root) {
        return Err(invalid());
    }
    if !real.is_file() {
        return Err(missing());
    }
    Ok(real)
}

/// The real path of `templates/` (created when missing), refused with `shown`
/// when it or its nearest existing ancestor leaves the root.
fn real_dir(root: &Path, shown: &str) -> Result<PathBuf, WorkspaceError> {
    let invalid = || WorkspaceError::TemplatePathInvalid { path: shown.into() };
    let dir = root.join(TEMPLATES_DIR);
    let canon_root = dunce::canonicalize(root).map_err(|e| io_err(root, e))?;
    let inside = |p: &Path| dunce::canonicalize(p).is_ok_and(|p| p.starts_with(&canon_root));
    let existing = dir.ancestors().find(|a| a.symlink_metadata().is_ok());
    if !existing.is_some_and(inside) {
        return Err(invalid());
    }
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
    let real = dunce::canonicalize(&dir).map_err(|e| io_err(&dir, e))?;
    if !real.starts_with(&canon_root) {
        return Err(invalid());
    }
    Ok(real)
}

/// `name` as a file-name slug; blank names and names with a path separator,
/// `..` or a control character are refused.
fn name_slug(name: &str) -> Result<String, WorkspaceError> {
    if name.trim().is_empty()
        || name.contains(['/', '\\'])
        || name.contains("..")
        || name.chars().any(char::is_control)
    {
        return Err(WorkspaceError::TemplateNameInvalid { name: name.into() });
    }
    Ok(slugify(name))
}

#[cfg(test)]
mod tests;
