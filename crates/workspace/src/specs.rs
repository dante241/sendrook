//! Raw OpenAPI spec files under `specs/` (not part of the model).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::slug::slugify;
use crate::{
    TrashBin, WorkspaceError, drop_files, fingerprint, io_err, remove_files, write_atomic,
};

pub const SPECS_DIR: &str = "specs";
/// Largest spec file read as text.
pub const SPEC_FILE_LIMIT: u64 = 50 * 1024 * 1024;

/// A spec file: `path` relative to the root (`specs/…`, `/`-separated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecFile {
    pub path: String,
    pub bytes: u64,
}

/// Whether the workspace path `path` (`specs/…`, `/`-separated) names a spec
/// file: a `yaml`/`yml`/`json` file with no hidden part (temp files included).
/// The one rule for `list_specs` and for the engine's spec watcher, which
/// adopts it in its own change (`sendrook-engine` `watch.rs`).
pub fn is_spec_file(path: &str) -> bool {
    let Some(rest) = path
        .strip_prefix(SPECS_DIR)
        .and_then(|r| r.strip_prefix('/'))
    else {
        return false;
    };
    let ext = rest.rsplit_once('.').map(|(_, e)| e);
    matches!(ext, Some("yaml" | "yml" | "json"))
        && rest
            .split('/')
            .all(|c| !c.is_empty() && !c.starts_with('.'))
}

/// Every spec file under `specs/`, sorted by `path`. Symlinks leaving the
/// root are skipped, and so is all of `specs/` when it leaves the root.
pub fn list_specs(root: &Path) -> Result<Vec<SpecFile>, WorkspaceError> {
    let dir = root.join(SPECS_DIR);
    if !dir.is_dir() {
        return Ok(vec![]);
    }
    let canon_root = root.canonicalize().map_err(|e| io_err(root, e))?;
    if !dir.canonicalize().is_ok_and(|d| d.starts_with(&canon_root)) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    collect(&canon_root, &dir, SPECS_DIR, &mut out)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

fn collect(
    root: &Path,
    dir: &Path,
    rel: &str,
    out: &mut Vec<SpecFile>,
) -> Result<(), WorkspaceError> {
    for entry in fs::read_dir(dir).map_err(|e| io_err(dir, e))? {
        let entry = entry.map_err(|e| io_err(dir, e))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| io_err(&path, e))?;
        let rel = format!("{rel}/{name}");
        if kind.is_dir() {
            collect(root, &path, &rel, out)?;
            continue;
        }
        if !is_spec_file(&rel) {
            continue;
        }
        if kind.is_symlink() && !path.canonicalize().is_ok_and(|p| p.starts_with(root)) {
            continue;
        }
        // Follows a symlink to its target; a dangling one is skipped.
        match fs::metadata(&path) {
            Ok(m) if m.is_file() => out.push(SpecFile {
                path: rel,
                bytes: m.len(),
            }),
            _ => {}
        }
    }
    Ok(())
}

/// The real path of the spec file at `path`: `specs/…` without `.`/`..`
/// parts, in a folder inside the root, resolved through symlinks to a file
/// inside the root (AR-86).
fn resolve(root: &Path, path: &str) -> Result<PathBuf, WorkspaceError> {
    let invalid = || WorkspaceError::SpecPathInvalid { path: path.into() };
    let rest = path
        .strip_prefix(SPECS_DIR)
        .and_then(|r| r.strip_prefix('/'))
        .ok_or_else(invalid)?;
    if rest.contains('\\') || rest.split('/').any(|c| matches!(c, "" | "." | "..")) {
        return Err(invalid());
    }
    let full = root.join(path);
    let canon_root = root.canonicalize().map_err(|e| io_err(root, e))?;
    match parent_of(&full).canonicalize() {
        Ok(dir) if dir.starts_with(&canon_root) => {}
        Ok(_) => return Err(invalid()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(WorkspaceError::SpecNotFound { path: path.into() });
        }
        Err(e) => return Err(io_err(&full, e)),
    }
    let real = match full.canonicalize() {
        Ok(p) => p,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(WorkspaceError::SpecNotFound { path: path.into() });
        }
        Err(e) => return Err(io_err(&full, e)),
    };
    if !real.starts_with(&canon_root) {
        return Err(invalid());
    }
    if !real.is_file() {
        return Err(WorkspaceError::SpecNotFound { path: path.into() });
    }
    Ok(real)
}

fn parent_of(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

/// The real path of folder `dir` (created when missing), refused when it or
/// its nearest existing ancestor leaves the root; `shown` names it in errors.
fn real_dir(root: &Path, dir: &Path, shown: &str) -> Result<PathBuf, WorkspaceError> {
    let canon_root = root.canonicalize().map_err(|e| io_err(root, e))?;
    let inside = |p: &Path| p.canonicalize().is_ok_and(|p| p.starts_with(&canon_root));
    let existing = dir.ancestors().find(|a| a.symlink_metadata().is_ok());
    if !existing.is_some_and(inside) {
        return Err(WorkspaceError::SpecPathInvalid { path: shown.into() });
    }
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let real = dir.canonicalize().map_err(|e| io_err(dir, e))?;
    if !real.starts_with(&canon_root) {
        return Err(WorkspaceError::SpecPathInvalid { path: shown.into() });
    }
    Ok(real)
}

/// Text and revision of the spec at `path`.
pub fn read_spec(root: &Path, path: &str) -> Result<(String, String), WorkspaceError> {
    let real = resolve(root, path)?;
    let bytes = fs::metadata(&real).map_err(|e| io_err(&real, e))?.len();
    if bytes > SPEC_FILE_LIMIT {
        return Err(WorkspaceError::SpecTooLarge {
            bytes,
            max: SPEC_FILE_LIMIT,
        });
    }
    let bytes = fs::read(&real).map_err(|e| io_err(&real, e))?;
    let revision = spec_revision(&bytes);
    let text =
        String::from_utf8(bytes).map_err(|_| WorkspaceError::SpecNotUtf8 { path: path.into() })?;
    Ok((text, revision))
}

/// Writes `text` atomically when the file still has revision `expected`; the
/// new revision. With no `expected`, a missing file is created again.
pub fn write_spec(
    root: &Path,
    path: &str,
    text: &str,
    expected: Option<&str>,
) -> Result<String, WorkspaceError> {
    let real = match resolve(root, path) {
        Ok(real) => real,
        Err(WorkspaceError::SpecNotFound { .. }) if expected.is_none() => {
            let full = root.join(path);
            let file = full.file_name().unwrap_or_default();
            real_dir(root, parent_of(&full), path)?.join(file)
        }
        Err(e) => return Err(e),
    };
    if let Some(expected) = expected {
        let on_disk = fs::read(&real).map_err(|e| io_err(&real, e))?;
        if spec_revision(&on_disk) != expected {
            return Err(WorkspaceError::SpecChangedOnDisk { path: path.into() });
        }
    }
    write_atomic(&real, text.as_bytes())?;
    Ok(spec_revision(text.as_bytes()))
}

/// `name` as a file-name slug; blank names and names with a path separator,
/// `..` or a control character are refused.
fn name_slug(name: &str) -> Result<String, WorkspaceError> {
    if name.trim().is_empty()
        || name.contains(['/', '\\'])
        || name.contains("..")
        || name.chars().any(char::is_control)
    {
        return Err(WorkspaceError::SpecPathInvalid { path: name.into() });
    }
    Ok(slugify(name))
}

/// Creates `specs/<slug of name>.yaml` (`-2`… when taken) with `text`; its path.
pub fn create_spec(root: &Path, name: &str, text: &str) -> Result<String, WorkspaceError> {
    let slug = name_slug(name)?;
    let dir = real_dir(root, &root.join(SPECS_DIR), SPECS_DIR)?;
    let stem = (1..)
        .map(|n| match n {
            1 => slug.clone(),
            n => format!("{slug}-{n}"),
        })
        .find(|s| dir.join(format!("{s}.yaml")).symlink_metadata().is_err())
        .unwrap_or(slug);
    let file = format!("{stem}.yaml");
    write_atomic(&dir.join(&file), text.as_bytes())?;
    Ok(format!("{SPECS_DIR}/{file}"))
}

/// Renames the spec at `path` to `name`, keeping its extension; the new path.
pub fn rename_spec(root: &Path, path: &str, name: &str) -> Result<String, WorkspaceError> {
    let slug = name_slug(name)?;
    resolve(root, path)?;
    let (dir, file) = path.rsplit_once('/').unwrap_or((SPECS_DIR, path));
    let ext = file.rsplit_once('.').map_or("", |(_, e)| e);
    let target = format!("{dir}/{slug}.{ext}");
    if target == path {
        return Ok(target);
    }
    let to = root.join(&target);
    if to.symlink_metadata().is_ok() {
        return Err(WorkspaceError::SpecExists { path: target });
    }
    let from = root.join(path);
    fs::rename(&from, &to).map_err(|e| io_err(&from, e))?;
    Ok(target)
}

/// Moves the spec at `path` to `bin` (deleted when there is none); a symlink
/// goes itself, its target stays.
pub fn trash_spec(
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

/// Revision of spec bytes: 16 hex digits, in memory only.
pub fn spec_revision(bytes: &[u8]) -> String {
    format!("{:016x}", fingerprint(bytes))
}

#[cfg(test)]
mod tests;
