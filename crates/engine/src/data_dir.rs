//! The data folder (`history.sqlite`, `cookies/`): the one in effect, a request to use
//! another one (only recorded) and the move itself, done at the next start before the
//! history store or a cookie jar opens: copy, verify, switch the settings, remove the
//! old files. A failure before the switch removes what was copied and keeps the old
//! folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use sendrook_model::{DataDirMoved, DataDirNotice, Diagnostic, PendingDataDir, UserSettings};
use sendrook_storage::History;

use crate::{
    Engine, EngineError, EngineShared, SharedOptions, WorkspaceRegistry, path_str, root_of,
};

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

/// The data folder in effect after start-up and what to tell the user about it.
#[derive(Default)]
pub(crate) struct Startup {
    pub(crate) dir: Option<PathBuf>,
    pub(crate) warnings: Vec<Diagnostic>,
    pub(crate) notice: Option<DataDirNotice>,
}

/// Resolves the data folder from `settings` and applies a pending move, rewriting the
/// settings file on a switch or an abandoned move. Blocking.
pub(crate) fn start(options: &SharedOptions, settings: &mut UserSettings) -> Startup {
    let Some(default) = options.data_dir.clone() else {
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
        let mover = Mover {
            fs: options.data_dir_fs.as_deref(),
            settings_path: options.settings_path.as_deref(),
        };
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
    settings_path: Option<&'a Path>,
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
            if self.save(&next).is_ok() {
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
        let path = self.settings_path.unwrap_or(to);
        self.before(MoveStep::SwitchSettings, path)
            .map_err(|e| e.to_string())?;
        let mut next = settings.clone();
        next.data_dir = (root_of(to) != root_of(default)).then(|| path_str(to));
        next.pending_data_dir = None;
        self.save(&next).map_err(|e| e.to_string())?;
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

    fn save(&self, settings: &UserSettings) -> Result<(), EngineError> {
        let Some(path) = self.settings_path else {
            return Ok(());
        };
        let bytes = serde_json::to_vec_pretty(settings)
            .map_err(|e| EngineError::Internal(e.to_string()))?;
        Ok(sendrook_workspace::write_atomic(path, &bytes)?)
    }
}

fn ignore_missing(r: io::Result<()>) -> io::Result<()> {
    match r {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// The `*.json` regular files (not symlinks) of `dir`; none when it is missing.
fn jars(dir: &Path) -> io::Result<Vec<PathBuf>> {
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
fn occupied(dir: &Path) -> bool {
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
        if let Ok(root) = base.canonicalize() {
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

impl EngineShared {
    /// The data folder in effect (the `data_dir` setting when usable, else the default
    /// one); `None` without a data folder.
    pub fn data_dir(&self) -> Option<PathBuf> {
        self.data_dir.clone()
    }

    /// Problems with the configured data folder found at start-up.
    pub fn data_dir_warnings(&self) -> Vec<Diagnostic> {
        self.data_dir_warnings.clone()
    }

    /// What happened to the data folder at start-up (a move, its failure, a fallback);
    /// once, then `None`.
    pub fn take_data_dir_notice(&self) -> Option<DataDirNotice> {
        self.data_dir_notice
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

impl WorkspaceRegistry {
    /// Checks `target` (`None` = the default folder) and records it as the data folder
    /// to move to at the next start; the running engines keep the current one.
    pub async fn set_data_dir(
        &self,
        target: Option<PathBuf>,
        expected_revision: u64,
    ) -> Result<PendingDataDir, EngineError> {
        let shared = self.shared();
        let (default, current) = (shared.options.data_dir.clone(), shared.data_dir());
        let checked = self
            .blocking(move || check(target, default, current))
            .await??;
        let mut count = 0;
        for root in self.live_roots() {
            if let Some(engine) = self.live(&root) {
                count += engine.dirty_requests().await.len();
            }
        }
        if count > 0 {
            return Err(EngineError::DataDirUnsaved { count });
        }
        let pending = PendingDataDir {
            target: checked.as_deref().map(path_str),
        };
        let engine = Engine::with_shared(Arc::clone(shared));
        let mut settings = engine.user_settings();
        settings.pending_data_dir = Some(pending.clone());
        self.blocking(move || engine.set_user_settings_checked(settings, expected_revision))
            .await??;
        Ok(pending)
    }
}

/// `target` checked as a data folder (`None` = `default`): its absolute path, `None`
/// for the default folder. Blocking.
fn check(
    target: Option<PathBuf>,
    default: Option<PathBuf>,
    current: Option<PathBuf>,
) -> Result<Option<PathBuf>, EngineError> {
    let invalid = |path: &Path, reason: &str| EngineError::InvalidDataDir {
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
fn writable(dir: &Path) -> bool {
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
