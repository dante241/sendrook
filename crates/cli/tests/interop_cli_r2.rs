//! T26: `sendrook import` prints each warning once — the preview's before the
//! commit, then only what the commit added — and still prints the preview's when
//! the commit fails (AC-13.a). Expected warnings come from the same import through
//! the engine on a twin workspace, translated with the CLI's translator.

use std::collections::BTreeMap;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::task::{Context, Poll, Wake};
use std::time::Duration;

use assert_cmd::Command;
use sendrook_engine::Engine;
use sendrook_engine::i18n::Translator;
use sendrook_model::{Diagnostic, ImportReport, ParentRef, WorkspaceTemplate};

// ---------- helpers ----------

fn block_on<F: Future>(f: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn assert_exit(out: &Output, code: i32) {
    assert_eq!(
        out.status.code(),
        Some(code),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        stderr_of(out)
    );
}

/// `sendrook import <file> --workspace <ws>`.
fn cli_import(file: &Path, ws: &Path) -> Output {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-interop_cli_r2"),
    );
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        cmd.env_remove(var);
    }
    // Never the OS keychain: an import holding secrets would write to it.
    cmd.env("SENDROOK_SECRET_STORE", "none");
    cmd.timeout(Duration::from_secs(60));
    cmd.args(["import", s(file), "--workspace", s(ws)])
        .output()
        .unwrap()
}

fn empty_workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    block_on(engine.create_workspace(dir.path(), "Target", WorkspaceTemplate::Empty)).unwrap();
    dir
}

/// Preview warnings and commit report of `file` imported through the engine into a
/// fresh workspace.
fn engine_import(file: &Path) -> (Vec<Diagnostic>, ImportReport) {
    let ws = empty_workspace();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    block_on(engine.open_workspace(ws.path())).unwrap();
    let batch = block_on(engine.import_preview_paths(vec![file.to_path_buf()])).unwrap();
    let mut warnings = batch.warnings.clone();
    let mut keys = Vec::new();
    for source in &batch.sources {
        warnings.extend(source.warnings.iter().cloned());
        keys.extend(source.items.iter().map(|i| i.key.clone()));
    }
    let revision = block_on(engine.environments()).unwrap().revision;
    let report =
        block_on(engine.import_commit(batch.id, ParentRef::Workspace, keys, revision)).unwrap();
    (warnings, report)
}

/// `report` minus `preview`, counting duplicates (each preview warning cancels one
/// equal report warning).
fn commit_added(preview: &[Diagnostic], report: &[Diagnostic]) -> Vec<Diagnostic> {
    let mut left: Vec<&Diagnostic> = preview.iter().collect();
    report
        .iter()
        .filter(|w| match left.iter().position(|p| p == w) {
            Some(i) => {
                left.remove(i);
                false
            }
            None => true,
        })
        .cloned()
        .collect()
}

/// How many times each translated warning line is expected.
fn expected_counts(t: &Translator, warnings: &[Diagnostic]) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for w in warnings {
        *out.entry(t.diagnostic(w)).or_insert(0) += 1;
    }
    out
}

/// A Postman collection whose request keeps an event of a kind Sendrook does not run (a
/// preview warning) and sends a literal bearer token (a warning only the commit finds).
fn leaky_file() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("leaky.postman_collection.json");
    fs::write(
        &path,
        r#"{
  "info": {
    "name": "Leaky API",
    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
  },
  "item": [
    {
      "name": "Me",
      "event": [
        { "listen": "beforeQuery", "script": { "type": "text/javascript", "exec": ["// kept, not run"] } }
      ],
      "request": {
        "method": "GET",
        "url": "https://api.x/me",
        "header": [{ "key": "Authorization", "value": "Bearer abcdef0123456789abcdef" }]
      }
    }
  ]
}"#,
    )
    .unwrap();
    (dir, path)
}

/// The leaky fixture's preview warnings and commit-added warnings; both non-empty.
fn leaky_warnings(file: &Path) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    let (preview, report) = engine_import(file);
    let added = commit_added(&preview, &report.warnings);
    assert!(!preview.is_empty(), "fixture has preview warnings");
    assert!(!added.is_empty(), "fixture has commit-added warnings");
    (preview, added)
}

/// Makes every file and directory under `dir` read-only until dropped (Unix modes: a
/// read-only directory on Windows still accepts new files).
#[cfg(unix)]
struct ReadOnly(PathBuf);

#[cfg(unix)]
fn set_mode(dir: &Path, dirs: u32, files: u32) {
    use std::os::unix::fs::PermissionsExt;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            set_mode(&path, dirs, files);
            fs::set_permissions(&path, fs::Permissions::from_mode(dirs)).unwrap();
        } else {
            fs::set_permissions(&path, fs::Permissions::from_mode(files)).unwrap();
        }
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(dirs)).unwrap();
}

#[cfg(unix)]
impl ReadOnly {
    fn new(dir: &Path) -> Self {
        set_mode(dir, 0o555, 0o444);
        ReadOnly(dir.to_path_buf())
    }
}

#[cfg(unix)]
impl Drop for ReadOnly {
    fn drop(&mut self) {
        set_mode(&self.0, 0o755, 0o644);
    }
}

// ---------- each warning once, preview first ----------

#[test]
fn ac_13_a_import_prints_each_warning_exactly_once() {
    let (_dir, file) = leaky_file();
    let (preview, added) = leaky_warnings(&file);
    let ws = empty_workspace();
    let out = cli_import(&file, ws.path());
    assert_exit(&out, 0);
    let err = stderr_of(&out);
    let t = Translator::new("en");
    let all: Vec<Diagnostic> = preview.iter().chain(&added).cloned().collect();
    for (line, n) in expected_counts(&t, &all) {
        assert_eq!(err.matches(&line).count(), n, "{line:?} in stderr:\n{err}");
    }
}

#[test]
fn ac_13_a_import_prints_preview_warnings_before_commit_added_ones() {
    let (_dir, file) = leaky_file();
    let (preview, added) = leaky_warnings(&file);
    let ws = empty_workspace();
    let out = cli_import(&file, ws.path());
    assert_exit(&out, 0);
    let err = stderr_of(&out);
    let t = Translator::new("en");
    let last_preview = preview
        .iter()
        .map(|w| {
            let line = t.diagnostic(w);
            err.rfind(&line)
                .unwrap_or_else(|| panic!("{line:?} in {err}"))
        })
        .max()
        .unwrap();
    for w in &added {
        let line = t.diagnostic(w);
        let at = err
            .find(&line)
            .unwrap_or_else(|| panic!("{line:?} in {err}"));
        assert!(
            at > last_preview,
            "commit-added {line:?} comes after every preview warning:\n{err}"
        );
    }
}

// ---------- the commit fails: the preview's warnings were still printed ----------

#[cfg(unix)]
#[test]
fn ac_13_a_failed_commit_still_prints_preview_warnings() {
    let (_dir, file) = leaky_file();
    let (preview, _) = leaky_warnings(&file);
    let ws = empty_workspace();
    let _guard = ReadOnly::new(ws.path());
    // Control: running as a user who can write anyway (root) would not fail the commit.
    if fs::write(ws.path().join("probe"), b"x").is_ok() {
        eprintln!("skipped: read-only workspace is still writable (root?)");
        return;
    }
    let out = cli_import(&file, ws.path());
    assert!(
        !out.status.success(),
        "the commit into a read-only workspace fails: {}",
        stderr_of(&out)
    );
    let err = stderr_of(&out);
    let t = Translator::new("en");
    for w in &preview {
        let line = t.diagnostic(w);
        assert!(err.contains(&line), "{line:?} missing from stderr:\n{err}");
    }
}
