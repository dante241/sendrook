//! Reading the paths of an import batch (blocking IO only): which files become sources,
//! which are skipped with a warning, and the file-count and size limits, both checked
//! from directory listings and metadata before any file but a `bruno.json` is opened.
//!
//! Entries are typed with `file_type()`, which never follows a link: symlinks and
//! anything that is not a regular file or a folder are skipped unopened. Only the
//! paths given by the user are followed once. Files are opened without following a
//! link or blocking (unix), checked to be regular on the handle, and read up to the
//! smaller of the file limit and what is left of the batch budget, so a folder
//! changed after listing still cannot hang the walk or exceed the limits.
//!
//! Inside a Bruno collection only `bruno.json` and the `.bru` files not matched by its
//! `ignore` are read; other files are passed by name only and ignored paths are not
//! walked at all.

use std::fs::{self, File, FileType};
use std::io::Read;
use std::path::{Path, PathBuf};

use sendrook_import::{ImportError, Imported};
use sendrook_model::{Diagnostic, ErrorInfo, ImportFormat, PluginRef};

use crate::EngineError;
use crate::plugins::import::PluginRead;

/// Reads bytes (with their file name) no built-in format detects through the enabled
/// importer plugins; `None` when none claims them.
pub(super) type Ask<'a> = &'a dyn Fn(&[u8], &str) -> Option<Result<PluginRead, EngineError>>;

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
    /// A folder with `bruno.json`; `files` are relative to it.
    Bruno {
        path: PathBuf,
        name: String,
        files: Vec<(String, BrunoFile)>,
    },
    /// A given path that is neither a regular file nor a folder.
    Unreadable { path: PathBuf, name: String },
}

/// One file of a Bruno collection.
enum BrunoFile {
    /// A `.bru` file still to be read, with its listed length.
    Pending(PathBuf, u64),
    /// `bruno.json`, read during the walk to learn `ignore`.
    Read(Result<Vec<u8>, ErrorInfo>),
    /// Any other file: passed to the parser by name only, never opened.
    Listed,
}

/// A read source: its parsed content, or why it could not be read.
pub(super) struct Loaded {
    pub path: String,
    pub name: String,
    pub files: u32,
    pub result: Result<(ImportFormat, Imported), ErrorInfo>,
    /// The importer plugin that read it (`ImportFormat::Plugin`).
    pub plugin: Option<PluginRef>,
}

/// Every source of `paths` in order, plus the batch warnings of skipped entries; a
/// file no built-in format detects is offered to `ask`. Fails before reading anything
/// when the batch holds too many files or bytes.
pub(super) fn load(
    paths: &[PathBuf],
    ask: Ask<'_>,
) -> Result<(Vec<Loaded>, Vec<Diagnostic>), EngineError> {
    let mut walk = Walk::default();
    let mut planned = vec![];
    for input in paths {
        let path = std::path::absolute(input).unwrap_or_else(|_| input.clone());
        let name = base_name(&path);
        match fs::metadata(&path) {
            Ok(m) if m.is_dir() && is_bruno(&path) => {
                let files = walk.bruno(&path, &path)?;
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
            Planned::Bruno { files, .. } => files
                .iter()
                .filter_map(|f| match f.1 {
                    BrunoFile::Pending(_, len) => Some(len),
                    _ => None,
                })
                .collect(),
            Planned::Unreadable { .. } => vec![],
        })
        .filter(|len| *len <= FILE_LIMIT)
        .sum();
    if total > walk.budget {
        return Err(EngineError::ImportBatchTooLarge { limit: BATCH_LIMIT });
    }
    let mut budget = walk.budget;
    let mut warnings = walk.warnings;
    let mut loaded = vec![];
    for p in planned {
        if let Some(source) = read(p, &mut warnings, &mut budget, ask) {
            loaded.push(source);
        }
    }
    Ok((loaded, warnings))
}

struct Walk {
    regular: u32,
    /// Bytes the batch may still read.
    budget: u64,
    warnings: Vec<Diagnostic>,
}

impl Default for Walk {
    fn default() -> Self {
        Walk {
            regular: 0,
            budget: BATCH_LIMIT,
            warnings: vec![],
        }
    }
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
            let name = shown(root, dir);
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
                let files = self.bruno(root, &path)?;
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

    /// The files of the Bruno collection at `collection`, relative to it: `bruno.json`
    /// read, then every regular file not matched by its `ignore`.
    fn bruno(
        &mut self,
        root: &Path,
        collection: &Path,
    ) -> Result<Vec<(String, BrunoFile)>, EngineError> {
        self.count()?;
        let config = read_file(&collection.join("bruno.json"), false, &mut self.budget);
        let config = config.map_err(|e| info(&e));
        let ignore = ignore_list(config.as_deref().unwrap_or_default());
        let mut files = vec![("bruno.json".to_owned(), BrunoFile::Read(config))];
        self.bruno_dir(root, collection, collection, &ignore, &mut files)?;
        Ok(files)
    }

    fn bruno_dir(
        &mut self,
        root: &Path,
        collection: &Path,
        dir: &Path,
        ignore: &[String],
        out: &mut Vec<(String, BrunoFile)>,
    ) -> Result<(), EngineError> {
        let Some(entries) = entries(dir) else {
            self.skip(shown(root, dir), "unreadable");
            return Ok(());
        };
        for (path, kind, len) in entries {
            let rel = relative(collection, &path);
            if rel == "bruno.json" || is_ignored(&rel, ignore) {
                continue;
            }
            if kind.is_symlink() {
                self.skip(relative(root, &path), "symlink");
            } else if kind.is_dir() {
                self.bruno_dir(root, collection, &path, ignore, out)?;
            } else if kind.is_file() {
                self.count()?;
                let file = if rel.ends_with(".bru") {
                    BrunoFile::Pending(path, len)
                } else {
                    BrunoFile::Listed
                };
                out.push((rel, file));
            } else {
                self.skip(relative(root, &path), "not_regular");
            }
        }
        Ok(())
    }
}

/// The `ignore` list of a `bruno.json` (the Bruno default when it has none or cannot be
/// decoded; the parser then reports the broken file).
fn ignore_list(config: &[u8]) -> Vec<String> {
    let decoded = sendrook_import::openapi::decode(config).ok();
    match decoded.as_ref().and_then(|v| v.get("ignore")?.as_array()) {
        Some(list) => list
            .iter()
            .filter_map(|v| Some(v.as_str()?.to_owned()))
            .collect(),
        None => vec!["node_modules".to_owned(), ".git".to_owned()],
    }
}

/// `rel` (relative to the collection) equals or lies below an `ignore` entry.
fn is_ignored(rel: &str, ignore: &[String]) -> bool {
    ignore.iter().any(|entry| {
        let entry = entry.trim_matches('/');
        !entry.is_empty()
            && rel
                .strip_prefix(entry)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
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

/// `path` relative to `root`, or its own name when it is `root` itself.
fn shown(root: &Path, path: &Path) -> String {
    let rel = relative(root, path);
    if rel.is_empty() { base_name(path) } else { rel }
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

/// Reads and parses `planned` within `budget`; `None` when a scanned file is skipped
/// (with a warning).
fn read(
    planned: Planned,
    warnings: &mut Vec<Diagnostic>,
    budget: &mut u64,
    ask: Ask<'_>,
) -> Option<Loaded> {
    let source = |path: &Path, name: String, files, result| Loaded {
        path: path.display().to_string(),
        name,
        files,
        result,
        plugin: None,
    };
    match planned {
        Planned::Unreadable { path, name } => {
            let e = unreadable(&path);
            Some(source(&path, name, 0, Err(info(&e))))
        }
        Planned::Bruno { path, name, files } => {
            let bru = files
                .iter()
                .filter(|f| matches!(f.1, BrunoFile::Pending(..)))
                .count();
            let bru = u32::try_from(bru).unwrap_or(u32::MAX);
            let result = bruno_collection(files, budget);
            Some(source(&path, name, bru, result))
        }
        Planned::File {
            path,
            name,
            scanned,
            ..
        } => {
            let file_name = base_name(&path);
            let bytes = match read_file(&path, !scanned, budget) {
                Ok(bytes) => bytes,
                Err(e) => return Some(source(&path, name, 1, Err(info(&e)))),
            };
            let detected = sendrook_import::detect(&bytes, &file_name);
            if detected.is_err()
                && let Some(read) = ask(&bytes, &file_name)
            {
                return Some(match read {
                    Ok((plugin, imported)) => Loaded {
                        plugin: Some(plugin),
                        ..source(&path, name, 1, Ok((ImportFormat::Plugin, imported)))
                    },
                    Err(e) => source(&path, name, 1, Err(info(&e))),
                });
            }
            let result = detected.and_then(|format| {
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

/// Every file of a Bruno collection read (within `budget`) and parsed together.
fn bruno_collection(
    files: Vec<(String, BrunoFile)>,
    budget: &mut u64,
) -> Result<(ImportFormat, Imported), ErrorInfo> {
    let mut read = Vec::with_capacity(files.len());
    for (rel, file) in files {
        let bytes = match file {
            BrunoFile::Pending(path, _) => read_file(&path, false, budget).map_err(|e| info(&e))?,
            BrunoFile::Read(bytes) => bytes?,
            BrunoFile::Listed => Vec::new(),
        };
        read.push((rel, bytes));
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

/// The bytes of the regular file at `path`, at most [`FILE_LIMIT`] and at most what is
/// left of `budget` (which the read uses up). The last component of `path` is only
/// followed when `follow` (a path the user gave).
fn read_file(path: &Path, follow: bool, budget: &mut u64) -> Result<Vec<u8>, EngineError> {
    let too_large = EngineError::ImportTooLarge { limit: FILE_LIMIT };
    let file = open(path, follow).map_err(|_| unreadable(path))?;
    let meta = file.metadata().map_err(|_| unreadable(path))?;
    if !meta.is_file() {
        return Err(unreadable(path));
    }
    if meta.len() > FILE_LIMIT {
        return Err(too_large);
    }
    let cap = FILE_LIMIT.min(*budget);
    let mut bytes = Vec::new();
    file.take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unreadable(path))?;
    let read = bytes.len() as u64;
    if read > FILE_LIMIT {
        return Err(too_large);
    }
    if read > *budget {
        return Err(EngineError::ImportBatchTooLarge { limit: BATCH_LIMIT });
    }
    *budget -= read;
    Ok(bytes)
}

/// Opens `path` for reading without blocking (a FIFO swapped in after listing) and,
/// unless `follow`, without following a symlink in its last component.
fn open(path: &Path, follow: bool) -> std::io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let nofollow = if follow { 0 } else { libc::O_NOFOLLOW };
        options.custom_flags(libc::O_NONBLOCK | nofollow);
    }
    #[cfg(not(unix))]
    let _ = follow;
    options.open(path)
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
