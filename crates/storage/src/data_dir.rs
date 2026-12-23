//! The data folder (`history.sqlite`, `cookies/`): the one in effect, a check of another
//! one to move to, and the move itself, done at the next start before the history store
//! or a cookie jar opens: copy, verify, switch the settings, remove the old files. A
//! failure before the switch removes what was copied and keeps the old folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sendrook_model::{DataDirMoved, DataDirNotice, Diagnostic, UserSettings};

use crate::History;

const DB: &str = "history.sqlite";
const DB_FILES: [&str; 3] = ["history.sqlite", "history.sqlite-wal", "history.sqlite-shm"];
const COOKIES: &str = "cookies";

/// A step of the data folder move, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveStep {
    CopyDb,
    CopyCookies,
    Verify,
    SwitchSettings,
    RemoveOld,
}

/// Called before each step of the move with the path the step works on; an error is
/// handled as an IO error of that step (fault injection for tests).
pub trait DataDirFs: Send + Sync {
    fn before(&self, step: MoveStep, path: &Path) -> io::Result<()>;
}

/// A data folder that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum DataDirError {
    #[error("{path} cannot be used as the data folder: {reason}")]
    Invalid { path: String, reason: String },
}

impl DataDirError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid { .. } => "settings.invalid_data_dir",
        }
    }
}

/// The data folder in effect after start-up and what to tell the user about it.
#[derive(Debug, Default)]
pub struct Startup {
    pub dir: Option<PathBuf>,
    pub warnings: Vec<Diagnostic>,
    pub notice: Option<DataDirNotice>,
}

/// Resolves the data folder from `settings` (`default` when its `data_dir` is unset or
/// unusable) and applies a pending move; `save` writes the settings on a switch or an
/// abandoned move. `fs` is called before each step. Blocking.
pub fn start(
    default: Option<&Path>,
    fs: Option<&dyn DataDirFs>,
    settings: &mut UserSettings,
    save: &dyn Fn(&UserSettings) -> io::Result<()>,
) -> Startup {
    let Some(default) = default.map(Path::to_path_buf) else {
        return Startup::default();
    };
    let mut warnings = Vec::new();
    let current = match settings.data_dir.as_deref().map(PathBuf::from) {
        Some(dir) if dir.is_absolute() && dir.is_dir() => dir,
        Some(dir) => {
            let path = path_str(&dir);
            warnings.push(
                Diagnostic::new(
                    "settings.data_dir_unavailable",
                    format!("the data folder {path} is unavailable, the default one is in use"),
                )
                .arg("path", path),
            );
            default.clone()
        }
        None => default.clone(),
    };
    let mut notice_warnings = warnings.clone();
    let mut moved = None;
    let mut dir = current.clone();
    if let Some(pending) = settings.pending_data_dir.clone() {
        let to = pending
            .target
            .map_or_else(|| default.clone(), PathBuf::from);
        let mover = Mover { fs, save };
        match mover.run(&current, &to, &default, settings) {
            Ok(Some(cleanup)) => {
                moved = Some(DataDirMoved {
                    from: path_str(&current),
                    to: path_str(&to),
                    warnings: cleanup,
                });
                dir = to;
            }
            Ok(None) => {}
            Err(reason) => notice_warnings.push(
                Diagnostic::new(
                    "settings.data_dir_copy_failed",
                    format!("the data folder was not moved: {reason}"),
                )
                .arg("reason", reason),
            ),
        }
    }
    let notice = (moved.is_some() || !notice_warnings.is_empty()).then_some(DataDirNotice {
        moved,
        warnings: notice_warnings,
    });
    Startup {
        dir: Some(dir),
        warnings,
        notice,
    }
}

struct Mover<'a> {
    fs: Option<&'a dyn DataDirFs>,
    save: &'a dyn Fn(&UserSettings) -> io::Result<()>,
}

/// What a copy created in the target, removed again when the move fails.
struct Created {
    dir: PathBuf,
    made_dir: bool,
    db: bool,
    cookies: bool,
}

impl Created {
    /// Removes what the copy wrote; nothing that was there before. Best effort.
    fn remove(&self) {
        if self.db {
            for name in DB_FILES {
                let _ = fs::remove_file(self.dir.join(name));
            }
        }
        if self.cookies {
            let _ = fs::remove_dir_all(self.dir.join(COOKIES));
        }
        if self.made_dir {
            // Only when still empty.
            let _ = fs::remove_dir(&self.dir);
        }
    }
}

impl Mover<'_> {
    fn before(&self, step: MoveStep, path: &Path) -> io::Result<()> {
        self.fs.map_or(Ok(()), |fs| fs.before(step, path))
    }

    /// Moves the data of `from` to `to` and records `to` in `settings`; the warnings of
    /// the old folder's removal, or `None` when there was nothing to move. On error
    /// (the reason) `from` stays in use. The pending move is dropped either way.
    fn run(
        &self,
        from: &Path,
        to: &Path,
        default: &Path,
        settings: &mut UserSettings,
    ) -> Result<Option<Vec<Diagnostic>>, String> {
        let abandon = |settings: &mut UserSettings| {
            let mut next = settings.clone();
            next.pending_data_dir = None;
            // Not saved: the move is tried again at the next start.
            if (self.save)(&next).is_ok() {
                *settings = next;
            }
        };
        if root_of(from) == root_of(to) {
            abandon(settings);
            return Ok(None);
        }
        if in_jars(from, to) {
            abandon(settings);
            return Err(format!(
                "{} is inside the cookie folder of {}",
                to.display(),
                from.display()
            ));
        }
        if occupied(to) {
            abandon(settings);
            return Err(format!("{} already holds data", to.display()));
        }
        let mut created = Created {
            dir: to.to_path_buf(),
            made_dir: !to.exists(),
            db: false,
            cookies: false,
        };
        let switched = self
            .copy(from, to, &mut created)
            .and_then(|()| self.switch(to, default, settings));
        if let Err(reason) = switched {
            created.remove();
            abandon(settings);
            return Err(reason);
        }
        Ok(Some(self.remove_old(from)))
    }

    /// Copies the database and the cookie jars of `from` into `to`, then checks the
    /// copy. Blocking.
    fn copy(&self, from: &Path, to: &Path, created: &mut Created) -> Result<(), String> {
        let text = |e: &dyn std::fmt::Display| e.to_string();
        fs::create_dir_all(to).map_err(|e| text(&e))?;

        let db = to.join(DB);
        self.before(MoveStep::CopyDb, &db).map_err(|e| text(&e))?;
        let entries = if from.join(DB).is_file() {
            let source = History::open(&from.join(DB)).map_err(|e| text(&e))?;
            let entries = source.count().map_err(|e| text(&e))?;
            created.db = true;
            source.backup_to(&db).map_err(|e| text(&e))?;
            Some(entries)
        } else {
            None
        };

        let jars_to = to.join(COOKIES);
        self.before(MoveStep::CopyCookies, &jars_to)
            .map_err(|e| text(&e))?;
        let jars = jars(&from.join(COOKIES)).map_err(|e| text(&e))?;
        if !jars.is_empty() {
            created.cookies = true;
            fs::create_dir_all(&jars_to).map_err(|e| text(&e))?;
            for jar in &jars {
                fs::copy(jar, jars_to.join(file_name(jar))).map_err(|e| text(&e))?;
            }
        }

        self.before(MoveStep::Verify, to).map_err(|e| text(&e))?;
        if let Some(entries) = entries {
            let copied = History::open(&db)
                .and_then(|h| h.count())
                .map_err(|e| text(&e))?;
            if copied != entries {
                return Err(format!("{copied} of {entries} history entries copied"));
            }
        }
        for jar in &jars {
            let copy = jars_to.join(file_name(jar));
            let same =
                fs::read(jar).map_err(|e| text(&e))? == fs::read(&copy).map_err(|e| text(&e))?;
            if !same {
                return Err(format!("{} differs from its copy", jar.display()));
            }
        }
        Ok(())
    }

    /// Records `to` (no key for `default`) and drops the pending move.
    fn switch(&self, to: &Path, default: &Path, settings: &mut UserSettings) -> Result<(), String> {
        self.before(MoveStep::SwitchSettings, to)
            .map_err(|e| e.to_string())?;
        let mut next = settings.clone();
        next.data_dir = (root_of(to) != root_of(default)).then(|| path_str(to));
        next.pending_data_dir = None;
        (self.save)(&next).map_err(|e| e.to_string())?;
        *settings = next;
        Ok(())
    }

    /// Removes the database files and the jars of the old folder; a warning when that
    /// fails.
    fn remove_old(&self, from: &Path) -> Vec<Diagnostic> {
        let removed = self.before(MoveStep::RemoveOld, from).and_then(|()| {
            for name in DB_FILES {
                ignore_missing(fs::remove_file(from.join(name)))?;
            }
            // Removes a symlink itself, never what it points to.
            ignore_missing(fs::remove_dir_all(from.join(COOKIES)))
        });
        match removed {
            Ok(()) => Vec::new(),
            Err(_) => {
                let path = path_str(from);
                vec![
                    Diagnostic::new(
                        "settings.data_dir_cleanup_failed",
                        format!("the data was moved, but {path} could not be cleaned up"),
                    )
                    .arg("path", path),
                ]
            }
        }
    }
}

fn ignore_missing(r: io::Result<()>) -> io::Result<()> {
    match r {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// The `*.json` regular files (not symlinks) of `dir`; none when it is missing.
pub fn jars(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_file() && path.extension().is_some_and(|e| e == "json") {
            out.push(path);
        }
    }
    Ok(out)
}

fn file_name(path: &Path) -> &std::ffi::OsStr {
    path.file_name().unwrap_or_default()
}

/// `dir` already holds a database or cookie jars.
pub fn occupied(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join(DB)).is_ok() || fs::symlink_metadata(dir.join(COOKIES)).is_ok()
}

/// `dir` lies in the jar folder of `current`, which a move removes once it is done.
fn in_jars(current: &Path, dir: &Path) -> bool {
    resolved(dir).starts_with(root_of(current).join(COOKIES))
}

/// `path` with its nearest existing ancestor resolved (as is when none resolves).
fn resolved(path: &Path) -> PathBuf {
    let mut base = path;
    let mut rest = Vec::new();
    loop {
        if let Ok(root) = dunce::canonicalize(base) {
            return root.join(rest.iter().rev().collect::<PathBuf>());
        }
        match (base.parent(), base.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                base = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// `dir` canonicalized, as is when that fails.
fn root_of(dir: &Path) -> PathBuf {
    dunce::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// `target` checked as a data folder (`None` = `default`) against the folder in effect
/// (`current`): its absolute path, `None` for the default folder. Blocking.
pub fn check(
    target: Option<PathBuf>,
    default: Option<PathBuf>,
    current: Option<PathBuf>,
) -> Result<Option<PathBuf>, DataDirError> {
    let invalid = |path: &Path, reason: &str| DataDirError::Invalid {
        path: path_str(path),
        reason: reason.to_owned(),
    };
    let dir = match (&target, &default) {
        (Some(t), _) if !t.is_absolute() => return Err(invalid(t, "relative")),
        (Some(t), _) => t.clone(),
        (None, Some(d)) => d.clone(),
        (None, None) => return Err(invalid(Path::new(""), "not_writable")),
    };
    if current
        .as_deref()
        .is_some_and(|c| root_of(c) == root_of(&dir) || in_jars(c, &dir))
    {
        return Err(invalid(&dir, "same"));
    }
    if !writable(&dir) {
        return Err(invalid(&dir, "not_writable"));
    }
    if occupied(&dir) {
        return Err(invalid(&dir, "not_empty"));
    }
    Ok(target.map(|_| root_of(&dir)))
}

/// `dir` can be created and a file written in it. The probe never opens an existing
/// entry, so a link left under its name is removed, not followed.
pub fn writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".sendrook-write-test");
    let create = || {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
    };
    let written = match create() {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            fs::remove_file(&probe).is_ok() && create().is_ok()
        }
        Err(_) => false,
    };
    written && fs::remove_file(&probe).is_ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn reason(r: Result<Option<PathBuf>, DataDirError>) -> String {
        match r {
            Err(DataDirError::Invalid { reason, .. }) => reason,
            Ok(dir) => panic!("accepted: {dir:?}"),
        }
    }

    #[test]
    fn check_rejects_a_relative_target() {
        let err = check(Some(PathBuf::from("rel/x")), None, None).unwrap_err();
        assert_eq!(err.code(), "settings.invalid_data_dir");
        assert_eq!(
            reason(check(Some(PathBuf::from("rel/x")), None, None)),
            "relative"
        );
    }

    #[test]
    fn check_rejects_an_occupied_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let with_db = tmp.path().join("db");
        fs::create_dir_all(&with_db).unwrap();
        fs::write(with_db.join(DB), b"").unwrap();
        let with_jars = tmp.path().join("jars");
        fs::create_dir_all(with_jars.join(COOKIES)).unwrap();
        for dir in [with_db, with_jars] {
            assert_eq!(reason(check(Some(dir), None, None)), "not_empty");
        }
        let empty = tmp.path().join("empty");
        assert_eq!(
            check(Some(empty.clone()), None, None).unwrap(),
            Some(root_of(&empty))
        );
    }

    #[test]
    fn writable_leaves_no_probe_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("new");
        assert!(writable(&dir));
        assert!(dir.is_dir());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn jars_lists_only_json_files_and_none_for_a_missing_dir() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(jars(&tmp.path().join("missing")).unwrap().is_empty());
        fs::write(tmp.path().join("a.json"), b"{}").unwrap();
        fs::write(tmp.path().join("b.txt"), b"").unwrap();
        fs::create_dir_all(tmp.path().join("c.json")).unwrap();
        assert_eq!(jars(tmp.path()).unwrap(), vec![tmp.path().join("a.json")]);
    }

    #[test]
    fn start_without_default_is_empty_startup() {
        let mut settings = UserSettings {
            pending_data_dir: Some(sendrook_model::PendingDataDir { target: None }),
            ..UserSettings::default()
        };
        let before = settings.clone();
        let startup = start(None, None, &mut settings, &|_| panic!("saved"));
        assert_eq!(startup.dir, None);
        assert!(startup.warnings.is_empty());
        assert_eq!(startup.notice, None);
        assert_eq!(settings, before);
    }
}
