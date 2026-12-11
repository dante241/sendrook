//! Reading the paths of an import batch (blocking IO only): which files become sources,
//! which are skipped with a warning, and the file-count and size limits, both checked
//! from directory listings and metadata before any file is opened.
//!
//! Entries are typed with `file_type()`, which never follows a link: symlinks and
//! anything that is not a regular file or a folder are skipped unopened. Only the
//! paths given by the user are followed once.

use std::fs::{self, File, FileType};
use std::io::Read;
use std::path::{Path, PathBuf};

use sendrook_import::{ImportError, Imported};
use sendrook_model::{Diagnostic, ErrorInfo, ImportFormat};

use crate::EngineError;

/// Largest file read (50 MiB).
pub(super) const FILE_LIMIT: u64 = 52_428_800;
/// Largest total of the files read by one batch (200 MiB).
const BATCH_LIMIT: u64 = 209_715_200;
/// Most regular files one batch looks at.
const MAX_FILES: u32 = 200;
/// Extensions whose JSON/YAML errors make a scanned file a failed source rather than
/// a skipped one.
const KNOWN_EXTENSIONS: [&str; 5] = ["json", "yaml", "yml", "har", "bru"];

/// A source found by the walk, not read yet.
enum Planned {
    /// `scanned`: found inside a folder rather than given directly.
    File {
        path: PathBuf,
        name: String,
        len: u64,
        scanned: bool,
    },
    /// A folder with `bruno.json`; `files` are `(relative path, path, length)`.
    Bruno {
        path: PathBuf,
        name: String,
        files: Vec<(String, PathBuf, u64)>,
    },
    /// A given path that is neither a regular file nor a folder.
    Unreadable { path: PathBuf, name: String },
}

/// A read source: its parsed content, or why it could not be read.
pub(super) struct Loaded {
    pub path: String,
    pub name: String,
    pub files: u32,
    pub result: Result<(ImportFormat, Imported), ErrorInfo>,
}

/// Every source of `paths` in order, plus the batch warnings of skipped entries.
/// Fails before reading anything when the batch holds too many files or bytes.
pub(super) fn load(paths: &[PathBuf]) -> Result<(Vec<Loaded>, Vec<Diagnostic>), EngineError> {
    let mut walk = Walk::default();
    let mut planned = vec![];
    for input in paths {
        let path = std::path::absolute(input).unwrap_or_else(|_| input.clone());
        let name = base_name(&path);
        match fs::metadata(&path) {
            Ok(m) if m.is_dir() && is_bruno(&path) => {
                let files = walk.bruno(&path, &path, &path)?;
                planned.push(Planned::Bruno { path, name, files });
            }
            Ok(m) if m.is_dir() => {
                let mut found = vec![];
                walk.folder(&path, &path, &mut found)?;
                found.sort_by(|a, b| a.0.cmp(&b.0));
                planned.extend(found.into_iter().map(|(_, p)| p));
            }
            Ok(m) if m.is_file() => {
                walk.count()?;
                let len = m.len();
                planned.push(Planned::File {
                    path,
                    name,
                    len,
                    scanned: false,
                });
            }
            _ => planned.push(Planned::Unreadable { path, name }),
        }
    }
    let total: u64 = planned
        .iter()
        .flat_map(|p| match p {
            Planned::File { len, .. } => vec![*len],
            Planned::Bruno { files, .. } => files.iter().map(|f| f.2).collect(),
            Planned::Unreadable { .. } => vec![],
        })
        .filter(|len| *len <= FILE_LIMIT)
        .sum();
    if total > BATCH_LIMIT {
        return Err(EngineError::ImportBatchTooLarge { limit: BATCH_LIMIT });
    }
    let mut warnings = walk.warnings;
    let mut loaded = vec![];
    for p in planned {
        if let Some(source) = read(p, &mut warnings) {
            loaded.push(source);
        }
    }
    Ok((loaded, warnings))
}

#[derive(Default)]
struct Walk {
    regular: u32,
    warnings: Vec<Diagnostic>,
}

impl Walk {
    /// Counts one more regular file; fails on the one past the limit.
    fn count(&mut self) -> Result<(), EngineError> {
        self.regular += 1;
        if self.regular > MAX_FILES {
            return Err(EngineError::ImportTooManyFiles { limit: MAX_FILES });
        }
        Ok(())
    }

    fn skip(&mut self, file: String, reason: &str) {
        self.warnings.push(file_skipped(file, reason));
    }

    /// Sources under `dir`, keyed by their path relative to the input `root`.
    fn folder(
        &mut self,
        root: &Path,
        dir: &Path,
        out: &mut Vec<(String, Planned)>,
    ) -> Result<(), EngineError> {
        let Some(entries) = entries(dir) else {
            let name = relative(root, dir);
            out.push((
                name.clone(),
                Planned::Unreadable {
                    path: dir.to_path_buf(),
                    name,
                },
            ));
            return Ok(());
        };
        for (path, kind, len) in entries {
            let rel = relative(root, &path);
            if kind.is_symlink() {
                self.skip(rel, "symlink");
            } else if kind.is_dir() && is_bruno(&path) {
                let files = self.bruno(root, &path, &path)?;
                let planned = Planned::Bruno {
                    path,
                    name: rel.clone(),
                    files,
                };
                out.push((rel, planned));
            } else if kind.is_dir() {
                self.folder(root, &path, out)?;
            } else if kind.is_file() {
                self.count()?;
                let planned = Planned::File {
                    path,
                    name: rel.clone(),
                    len,
                    scanned: true,
                };
                out.push((rel, planned));
            } else {
                self.skip(rel, "not_regular");
            }
        }
        Ok(())
    }

    /// Regular files of the Bruno collection at `collection`, relative to it.
    fn bruno(
        &mut self,
        root: &Path,
        collection: &Path,
        dir: &Path,
    ) -> Result<Vec<(String, PathBuf, u64)>, EngineError> {
        let mut files = vec![];
        for (path, kind, len) in entries(dir).unwrap_or_default() {
            if kind.is_symlink() {
                self.skip(relative(root, &path), "symlink");
            } else if kind.is_dir() {
                files.extend(self.bruno(root, collection, &path)?);
            } else if kind.is_file() {
                self.count()?;
                files.push((relative(collection, &path), path, len));
            } else {
                self.skip(relative(root, &path), "not_regular");
            }
        }
        Ok(files)
    }
}

/// The visible entries of `dir` (no hidden names, no `node_modules`) with their own
/// type and length, never following links; `None` when `dir` cannot be listed.
fn entries(dir: &Path) -> Option<Vec<(PathBuf, FileType, u64)>> {
    let mut out: Vec<(PathBuf, FileType, u64)> = fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            !name.starts_with('.') && name != "node_modules"
        })
        .filter_map(|e| {
            let kind = e.file_type().ok()?;
            let len = if kind.is_file() {
                e.metadata().map(|m| m.len()).unwrap_or(0)
            } else {
                0
            };
            Some((e.path(), kind, len))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Some(out)
}

/// Whether `dir` holds a regular `bruno.json`.
fn is_bruno(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join("bruno.json")).is_ok_and(|m| m.is_file())
}

/// `path` relative to `root`, `/`-separated.
fn relative(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

fn base_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub(super) fn file_skipped(file: String, reason: &str) -> Diagnostic {
    Diagnostic::new("import.file_skipped", format!("{file} skipped: {reason}"))
        .arg("file", file)
        .arg("reason", reason)
}

/// Reads and parses `planned`; `None` when a scanned file is skipped (with a warning).
fn read(planned: Planned, warnings: &mut Vec<Diagnostic>) -> Option<Loaded> {
    let source = |path: &Path, name: String, files, result| Loaded {
        path: path.display().to_string(),
        name,
        files,
        result,
    };
    match planned {
        Planned::Unreadable { path, name } => {
            let e = unreadable(&path);
            Some(source(&path, name, 0, Err(info(&e))))
        }
        Planned::Bruno { path, name, files } => {
            let bru = files.iter().filter(|f| f.0.ends_with(".bru")).count();
            let bru = u32::try_from(bru).unwrap_or(u32::MAX);
            let result = bruno_collection(files);
            Some(source(&path, name, bru, result))
        }
        Planned::File {
            path,
            name,
            len,
            scanned,
        } => {
            let file_name = base_name(&path);
            let bytes = match read_file(&path, len) {
                Ok(bytes) => bytes,
                Err(e) => return Some(source(&path, name, 1, Err(info(&e)))),
            };
            let result = sendrook_import::detect(&bytes, &file_name).and_then(|format| {
                let imported = sendrook_import::parse_file(format, &bytes, &file_name)?;
                Ok((format, imported))
            });
            match result {
                Ok(parsed) => Some(source(&path, name, 1, Ok(parsed))),
                Err(e) => match skip_reason(&e, &file_name).filter(|_| scanned) {
                    Some(reason) => {
                        warnings.push(file_skipped(name, reason));
                        None
                    }
                    None => Some(source(&path, name, 1, Err(info(&e.into())))),
                },
            }
        }
    }
}

/// Every file of a Bruno collection read and parsed together.
fn bruno_collection(
    files: Vec<(String, PathBuf, u64)>,
) -> Result<(ImportFormat, Imported), ErrorInfo> {
    let mut read = Vec::with_capacity(files.len());
    for (rel, path, len) in files {
        read.push((rel, read_file(&path, len).map_err(|e| info(&e))?));
    }
    let imported = sendrook_import::bruno::parse_collection(&read).map_err(|e| info(&e.into()))?;
    Ok((ImportFormat::Bruno, imported))
}

/// Why a scanned file that failed detection is skipped, or `None` when it is a
/// failed source.
fn skip_reason(e: &ImportError, file_name: &str) -> Option<&'static str> {
    let known = file_name
        .rsplit_once('.')
        .is_some_and(|(_, ext)| KNOWN_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()));
    match e.code() {
        "import.empty" => Some("empty"),
        "import.unknown_format" => Some("unknown_format"),
        "import.json" | "import.yaml" if !known => Some("unknown_format"),
        _ => None,
    }
}

/// The bytes of the regular file at `path` (`len` from its metadata), at most
/// [`FILE_LIMIT`].
fn read_file(path: &Path, len: u64) -> Result<Vec<u8>, EngineError> {
    let too_large = EngineError::ImportTooLarge { limit: FILE_LIMIT };
    if len > FILE_LIMIT {
        return Err(too_large);
    }
    let file = File::open(path).map_err(|_| unreadable(path))?;
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unreadable(path))?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(too_large);
    }
    Ok(bytes)
}

fn unreadable(path: &Path) -> EngineError {
    EngineError::ImportUnreadable {
        path: path.display().to_string(),
    }
}

/// `e` as the UI receives it.
fn info(e: &EngineError) -> ErrorInfo {
    ErrorInfo {
        code: e.code().into(),
        message: e.to_string(),
        detail: e.args(),
    }
}
