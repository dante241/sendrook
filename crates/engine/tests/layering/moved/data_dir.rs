//! The data directory mover lives in sendrook-storage.

// Contract: (a) move steps in order through `DataDirFs`, a failed step keeps the old folder;
// (b) an unusable folder falls back to the default with a warning; (c) error codes are
// checked by `--test data_dir`; (d) storage depends on exactly model + workspace.
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use regex::Regex;
use sendrook_model::{DataDirNotice, Diagnostic, PendingDataDir, UserSettings};
use sendrook_storage::data_dir::{DataDirError, Startup};
use sendrook_storage::{DataDirFs, MoveStep};

use super::super::{allowed, cargo_metadata, normal_deps};
use super::common::{code, read, repo_root, rust_files};

/// The `start` contract: default folder, fault-injection port, settings edited in
/// place and the settings writer.
type StartFn = fn(
    Option<&Path>,
    Option<&dyn DataDirFs>,
    &mut UserSettings,
    &dyn Fn(&UserSettings) -> io::Result<()>,
) -> Startup;

/// The mover's public items live in `sendrook_storage` (`DataDirFs`, `MoveStep`,
/// `data_dir::{start, Startup, check, writable, jars, occupied, DataDirError}`);
/// the engine has no `data_dir.rs` / `data_dir/` module and defines neither the
/// port nor the step enum, while `EngineShared::data_dir*` and `set_data_dir`
/// stay in the engine.
#[test]
fn moved_data_dir_left_the_engine() {
    let _: fn(&dyn DataDirFs) = |_| {};
    let _: Option<MoveStep> = None;
    let _: StartFn = sendrook_storage::data_dir::start;
    let _ = sendrook_storage::data_dir::check;
    let _ = sendrook_storage::data_dir::writable;
    let _ = sendrook_storage::data_dir::jars;
    let _ = sendrook_storage::data_dir::occupied;
    fn is_error<E: std::error::Error>() {}
    is_error::<DataDirError>();
    let Startup {
        dir,
        warnings,
        notice,
    } = Startup::default();
    let _: (Option<PathBuf>, Vec<Diagnostic>, Option<DataDirNotice>) = (dir, warnings, notice);

    let src = repo_root().join("crates/engine/src");
    for rel in ["data_dir.rs", "data_dir"] {
        assert!(
            !src.join(rel).exists(),
            "crates/engine/src/{rel} must be gone (the mover lives in sendrook-storage)"
        );
    }

    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut engine = String::new();
    for f in &files {
        let rel = f.strip_prefix(repo_root()).unwrap_or(f).to_string_lossy();
        engine.push_str(&code(&read(&rel)));
        engine.push('\n');
    }
    let defined: Vec<_> = [r"\btrait\s+DataDirFs\b", r"\benum\s+MoveStep\b"]
        .into_iter()
        .filter(|p| Regex::new(p).expect("regex").is_match(&engine))
        .collect();
    assert!(
        defined.is_empty(),
        "engine src must not define {defined:?} (they live in sendrook-storage)"
    );
    let kept: Vec<_> = [r"\bfn\s+data_dir\w*\b", r"\bfn\s+set_data_dir\b"]
        .into_iter()
        .filter(|p| !Regex::new(p).expect("regex").is_match(&engine))
        .collect();
    assert!(
        kept.is_empty(),
        "engine src must still define {kept:?} (EngineShared keeps its data folder API)"
    );
}

/// `default = None` gives an empty `Startup` and never writes the settings.
#[test]
fn moved_data_dir_start_without_default_is_empty() {
    let saved = Cell::new(0);
    let save = |_: &UserSettings| -> io::Result<()> {
        saved.set(saved.get() + 1);
        Ok(())
    };
    let mut settings = UserSettings::default();
    let before = settings.clone();
    let startup = sendrook_storage::data_dir::start(None, None, &mut settings, &save);
    assert_eq!(startup.dir, None);
    assert!(
        startup.warnings.is_empty(),
        "warnings: {:?}",
        startup.warnings
    );
    assert_eq!(startup.notice, None);
    assert_eq!(saved.get(), 0, "save must not be called");
    assert_eq!(settings, before, "settings unchanged");
}

/// With a default folder, no current folder in the settings and no pending move,
/// the default folder is in effect, nothing to report, nothing saved.
#[test]
fn moved_data_dir_start_uses_the_default_folder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let saved = Cell::new(0);
    let save = |_: &UserSettings| -> io::Result<()> {
        saved.set(saved.get() + 1);
        Ok(())
    };
    let mut settings = UserSettings::default();
    settings.data_dir = None;
    settings.pending_data_dir = None;
    let startup = sendrook_storage::data_dir::start(Some(tmp.path()), None, &mut settings, &save);
    assert_eq!(startup.dir.as_deref(), Some(tmp.path()));
    assert!(
        startup.warnings.is_empty(),
        "warnings: {:?}",
        startup.warnings
    );
    assert_eq!(startup.notice, None);
    assert_eq!(saved.get(), 0, "save must not be called");
}

/// Records every settings value `start` asks to save.
struct Saves(RefCell<Vec<UserSettings>>);

impl Saves {
    fn new() -> Self {
        Self(RefCell::new(Vec::new()))
    }

    fn save(&self, settings: &UserSettings) -> io::Result<()> {
        self.0.borrow_mut().push(settings.clone());
        Ok(())
    }

    fn all(&self) -> Vec<UserSettings> {
        self.0.borrow().clone()
    }
}

/// A canonical, existing temporary folder (`/var` vs `/private/var` on macOS).
fn folder(tmp: &tempfile::TempDir, name: &str) -> PathBuf {
    let dir = tmp.path().join(name);
    std::fs::create_dir_all(&dir).expect("create folder");
    dir.canonicalize().expect("canonicalize")
}

fn path_of(s: &str) -> PathBuf {
    PathBuf::from(s)
}

/// An existing absolute `settings.data_dir` is the folder in effect, not the
/// default; nothing to report, nothing saved, settings unchanged.
#[test]
fn moved_data_dir_start_reads_the_current_folder_from_the_settings() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (default, current) = (folder(&tmp, "default"), folder(&tmp, "current"));
    let saves = Saves::new();
    let mut settings = UserSettings::default();
    settings.data_dir = Some(current.to_string_lossy().into_owned());
    settings.pending_data_dir = None;
    let before = settings.clone();
    let startup =
        sendrook_storage::data_dir::start(Some(&default), None, &mut settings, &|s| saves.save(s));
    assert_eq!(startup.dir, Some(current));
    assert!(
        startup.warnings.is_empty(),
        "warnings: {:?}",
        startup.warnings
    );
    assert_eq!(startup.notice, None);
    assert!(saves.all().is_empty(), "save must not be called");
    assert_eq!(settings, before, "settings unchanged");
}

/// An unusable `settings.data_dir` (relative) falls back to the default folder
/// with a warning that is also part of the start-up notice.
#[test]
fn moved_data_dir_start_falls_back_to_the_default_for_an_unusable_folder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let default = folder(&tmp, "default");
    let saves = Saves::new();
    let mut settings = UserSettings::default();
    settings.data_dir = Some("relative/data".to_owned());
    settings.pending_data_dir = None;
    let startup =
        sendrook_storage::data_dir::start(Some(&default), None, &mut settings, &|s| saves.save(s));
    assert_eq!(startup.dir, Some(default));
    assert_eq!(
        startup.warnings.len(),
        1,
        "warnings: {:?}",
        startup.warnings
    );
    assert_eq!(startup.warnings[0].code, "settings.data_dir_unavailable");
    let notice = startup.notice.expect("notice");
    assert_eq!(notice.moved, None);
    assert_eq!(notice.warnings, startup.warnings);
    assert!(saves.all().is_empty(), "save must not be called");
}

/// A pending move from the current (default) folder to a new folder copies the
/// cookie jars, records the new folder and drops the pending move in `settings`
/// (in place and through `save`), removes the old jars and reports the move.
#[test]
fn moved_data_dir_start_applies_a_pending_move() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let default = folder(&tmp, "default");
    let target = tmp
        .path()
        .canonicalize()
        .expect("canonicalize")
        .join("target");
    std::fs::create_dir_all(default.join("cookies")).expect("cookies");
    std::fs::write(default.join("cookies/ws.json"), b"{\"cookies\":[]}").expect("jar");
    let saves = Saves::new();
    let mut settings = UserSettings::default();
    settings.data_dir = None;
    settings.pending_data_dir = Some(PendingDataDir {
        target: Some(target.to_string_lossy().into_owned()),
    });
    let startup =
        sendrook_storage::data_dir::start(Some(&default), None, &mut settings, &|s| saves.save(s));

    assert_eq!(startup.dir.as_deref(), Some(target.as_path()));
    assert_eq!(
        settings.data_dir.as_deref().map(path_of),
        Some(target.clone())
    );
    assert_eq!(settings.pending_data_dir, None);
    assert_eq!(
        saves.all().last(),
        Some(&settings),
        "the switched settings are saved"
    );
    assert_eq!(
        std::fs::read(target.join("cookies/ws.json")).expect("copied jar"),
        b"{\"cookies\":[]}"
    );
    assert!(!default.join("cookies").exists(), "old jars removed");
    let moved = startup.notice.expect("notice").moved.expect("moved");
    assert_eq!(path_of(&moved.from), default);
    assert_eq!(path_of(&moved.to), target);
    assert!(
        moved.warnings.is_empty(),
        "cleanup warnings: {:?}",
        moved.warnings
    );
}

/// `PendingDataDir { target: None }` moves back to the default folder: the
/// default is in effect afterwards and `settings.data_dir` is cleared.
#[test]
fn moved_data_dir_start_moves_back_to_the_default_folder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (default, current) = (folder(&tmp, "default"), folder(&tmp, "current"));
    std::fs::create_dir_all(current.join("cookies")).expect("cookies");
    std::fs::write(current.join("cookies/ws.json"), b"{}").expect("jar");
    let saves = Saves::new();
    let mut settings = UserSettings::default();
    settings.data_dir = Some(current.to_string_lossy().into_owned());
    settings.pending_data_dir = Some(PendingDataDir { target: None });
    let startup =
        sendrook_storage::data_dir::start(Some(&default), None, &mut settings, &|s| saves.save(s));

    assert_eq!(startup.dir.as_deref(), Some(default.as_path()));
    assert_eq!(settings.data_dir, None);
    assert_eq!(settings.pending_data_dir, None);
    assert_eq!(
        saves.all().last(),
        Some(&settings),
        "the switched settings are saved"
    );
    assert_eq!(
        std::fs::read(default.join("cookies/ws.json")).expect("copied jar"),
        b"{}"
    );
    let moved = startup.notice.expect("notice").moved.expect("moved");
    assert_eq!(path_of(&moved.from), current);
    assert_eq!(path_of(&moved.to), default);
}

/// Records the steps of a move; fails the first one when `fail` is set.
struct Steps {
    seen: std::sync::Mutex<Vec<MoveStep>>,
    fail: bool,
}

impl DataDirFs for Steps {
    fn before(&self, step: MoveStep, _path: &Path) -> io::Result<()> {
        self.seen.lock().expect("steps").push(step);
        if self.fail {
            return Err(io::Error::other("injected"));
        }
        Ok(())
    }
}

/// The `DataDirFs` port injected into `start` sees every step of a move in order;
/// a failure at the first step keeps the old folder, drops the pending move
/// without switching `settings.data_dir`, removes nothing from the old folder
/// and reports `settings.data_dir_copy_failed` in the notice.
#[test]
fn moved_data_dir_start_runs_the_move_through_the_injected_port() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (default, target) = (folder(&tmp, "default"), folder(&tmp, "target"));
    std::fs::create_dir_all(default.join("cookies")).expect("cookies");
    std::fs::write(default.join("cookies/ws.json"), b"{}").expect("jar");
    let pending = || {
        Some(PendingDataDir {
            target: Some(target.to_string_lossy().into_owned()),
        })
    };

    let failing = Steps {
        seen: std::sync::Mutex::new(Vec::new()),
        fail: true,
    };
    let saves = Saves::new();
    let mut settings = UserSettings::default();
    settings.data_dir = None;
    settings.pending_data_dir = pending();
    let startup =
        sendrook_storage::data_dir::start(Some(&default), Some(&failing), &mut settings, &|s| {
            saves.save(s)
        });
    assert_eq!(*failing.seen.lock().expect("steps"), vec![MoveStep::CopyDb]);
    assert_eq!(startup.dir.as_deref(), Some(default.as_path()));
    let notice = startup.notice.expect("notice");
    assert_eq!(notice.moved, None);
    let codes: Vec<_> = notice.warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(codes, ["settings.data_dir_copy_failed"]);
    assert_eq!(settings.data_dir, None, "not switched");
    assert_eq!(settings.pending_data_dir, None, "pending move dropped");
    assert_eq!(
        saves.all().last(),
        Some(&settings),
        "the dropped move is saved"
    );
    assert!(default.join("cookies/ws.json").is_file(), "old folder kept");
    assert!(
        !target.join("cookies").exists(),
        "nothing left in the target"
    );

    let recording = Steps {
        seen: std::sync::Mutex::new(Vec::new()),
        fail: false,
    };
    let saves = Saves::new();
    settings.pending_data_dir = pending();
    let startup =
        sendrook_storage::data_dir::start(Some(&default), Some(&recording), &mut settings, &|s| {
            saves.save(s)
        });
    assert_eq!(
        *recording.seen.lock().expect("steps"),
        vec![
            MoveStep::CopyDb,
            MoveStep::CopyCookies,
            MoveStep::Verify,
            MoveStep::SwitchSettings,
            MoveStep::RemoveOld,
        ]
    );
    assert_eq!(startup.dir.as_deref(), Some(target.as_path()));
    assert_eq!(
        settings.data_dir.as_deref().map(path_of),
        Some(target.clone())
    );
    assert_eq!(
        saves.all().last(),
        Some(&settings),
        "the switched settings are saved"
    );
}

/// sendrook-storage may depend on exactly {model, workspace}: `allowed()`, its
/// manifest (`sendrook-workspace` as a normal dependency through the workspace),
/// and the ARCHITECTURE.md L2 row.
#[test]
fn moved_data_dir_storage_depends_on_model_and_workspace() {
    let expected = BTreeSet::from(["sendrook-model", "sendrook-workspace"]);
    assert_eq!(
        allowed()["sendrook-storage"],
        expected,
        "allowed()[\"sendrook-storage\"]"
    );

    let meta = cargo_metadata(false);
    let internal: BTreeSet<&str> = normal_deps(&meta, "sendrook-storage")
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        internal, expected,
        "sendrook-storage normal sendrook-* deps"
    );

    let manifest = read("crates/storage/Cargo.toml");
    assert!(
        Regex::new(r#"(?m)^\s*sendrook-workspace\s*(\.\s*workspace\s*=\s*true|=\s*\{[^}]*\bworkspace\s*=\s*true)"#)
            .expect("regex")
            .is_match(&manifest),
        "crates/storage/Cargo.toml must take sendrook-workspace from the workspace"
    );

    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|')
                .nth(1)
                .is_some_and(|c| c.trim().trim_matches('`') == "sendrook-storage")
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-storage row");
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    assert_eq!(
        cells.get(2),
        Some(&"L2"),
        "layer of sendrook-storage: {row}"
    );
    let deps: BTreeSet<&str> = cells
        .get(3)
        .map(|c| c.split(',').map(|d| d.trim().trim_matches('`')).collect())
        .unwrap_or_default();
    assert_eq!(
        deps, expected,
        "allowed dependencies of sendrook-storage: {row}"
    );
}
