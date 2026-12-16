//! T24: warnings that only the commit knows (`ImportReport.warnings`) reach the
//! user of `sendrook import` — AC-13.a with AC-02.d/e and AC-07.g. The expected
//! warnings are computed in process: the same imports through the engine on a
//! twin workspace, translated with the CLI's translator.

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
use sendrook_model::{Diagnostic, ImportBatch, ImportReport, ParentRef, WorkspaceTemplate};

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

fn sendrook() -> Command {
    let mut cmd = Command::cargo_bin("sendrook").unwrap();
    // Never the machine's user settings (trust, recent workspaces).
    cmd.env(
        "SENDROOK_DATA_DIR",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/cli-data-interop_cli_ship"),
    );
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        cmd.env_remove(var);
    }
    // Never the OS keychain: an import holding secrets would write to it.
    cmd.env("SENDROOK_SECRET_STORE", "none");
    cmd.timeout(Duration::from_secs(60));
    cmd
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

/// `sendrook import <file> --workspace <ws> [extra…]`.
fn cli_import(file: &Path, ws: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["import", s(file), "--workspace", s(ws)];
    args.extend_from_slice(extra);
    sendrook().args(&args).output().unwrap()
}

/// Every file under `dir` with its bytes, recursively.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(snapshot(&path));
        } else {
            let bytes = fs::read(&path).unwrap();
            out.insert(path, bytes);
        }
    }
    out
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

/// The batch of `file` previewed by `engine`.
fn engine_batch(engine: &Engine, file: &Path) -> ImportBatch {
    block_on(engine.import_preview_paths(vec![file.to_path_buf()])).unwrap()
}

/// The batch-level and per-source warnings of `batch`.
fn batch_warnings(batch: &ImportBatch) -> Vec<Diagnostic> {
    let sources = batch
        .sources
        .iter()
        .flat_map(|s| s.warnings.iter().cloned());
    batch.warnings.iter().cloned().chain(sources).collect()
}

/// Every item of `file` committed by `engine` (as the CLI does); the report.
fn engine_commit(engine: &Engine, file: &Path) -> ImportReport {
    let batch = engine_batch(engine, file);
    let keys = batch
        .sources
        .iter()
        .flat_map(|s| &s.items)
        .map(|i| i.key.clone());
    let revision = block_on(engine.environments()).unwrap().revision;
    block_on(engine.import_commit(batch.id, ParentRef::Workspace, keys.collect(), revision))
        .unwrap()
}

/// Imports `files` one after the other into a fresh workspace through the engine;
/// the report of each commit.
fn engine_reports(files: &[&Path]) -> Vec<ImportReport> {
    let ws = empty_workspace();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    block_on(engine.open_workspace(ws.path())).unwrap();
    files
        .iter()
        .map(|file| engine_commit(&engine, file))
        .collect()
}

/// The preview warnings of `file` in a workspace that already holds `before`.
fn engine_preview_warnings(before: &[&Path], file: &Path) -> Vec<Diagnostic> {
    let ws = empty_workspace();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    block_on(engine.open_workspace(ws.path())).unwrap();
    for f in before {
        engine_commit(&engine, f);
    }
    batch_warnings(&engine_batch(&engine, file))
}

fn codes(warnings: &[Diagnostic]) -> Vec<&str> {
    warnings.iter().map(|w| w.code.as_str()).collect()
}

fn assert_has_all(err: &str, t: &Translator, warnings: &[Diagnostic]) {
    for w in warnings {
        let line = t.diagnostic(w);
        assert!(err.contains(&line), "{line:?} missing from stderr:\n{err}");
    }
}

fn assert_has_none(err: &str, t: &Translator, warnings: &[Diagnostic]) {
    for w in warnings {
        let line = t.diagnostic(w);
        assert!(!err.contains(&line), "{line:?} must not be printed:\n{err}");
    }
}

/// Postman fixtures written into a temp dir: environment `Dev`, globals with
/// `baseUrl`, and a collection whose request has a literal bearer token.
struct Files {
    _dir: tempfile::TempDir,
    env: PathBuf,
    globals: PathBuf,
    leaky: PathBuf,
}

fn files() -> Files {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, body: &str| {
        let path = dir.path().join(name);
        fs::write(&path, body).unwrap();
        path
    };
    let env = write(
        "dev.postman_environment.json",
        r#"{
  "name": "Dev",
  "values": [
    { "key": "baseUrl", "value": "https://dev.api.x", "type": "default", "enabled": true }
  ],
  "_postman_variable_scope": "environment"
}"#,
    );
    let globals = write(
        "workspace.postman_globals.json",
        r#"{
  "name": "Globals",
  "values": [
    { "key": "baseUrl", "value": "https://global.api.x", "type": "default", "enabled": true }
  ],
  "_postman_variable_scope": "globals"
}"#,
    );
    let leaky = write(
        "leaky.postman_collection.json",
        r#"{
  "info": {
    "name": "Leaky API",
    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
  },
  "item": [
    {
      "name": "Me",
      "request": {
        "method": "GET",
        "url": "https://api.x/me",
        "header": [{ "key": "Authorization", "value": "Bearer abcdef0123456789abcdef" }]
      }
    }
  ]
}"#,
    );
    Files {
        _dir: dir,
        env,
        globals,
        leaky,
    }
}

// ---------- AC-02.d: environment renamed on the second import ----------

#[test]
fn ac_02_d_second_env_import_prints_env_renamed_translated() {
    let f = files();
    let reports = engine_reports(&[&f.env, &f.env]);
    let renamed = &reports[1].warnings;
    assert!(
        codes(renamed).contains(&"import.env_renamed"),
        "the engine renames the second Dev: {renamed:?}"
    );

    let ws = empty_workspace();
    assert_exit(&cli_import(&f.env, ws.path(), &[]), 0);
    let out = cli_import(&f.env, ws.path(), &[]);
    assert_exit(&out, 0);
    assert_has_all(&stderr_of(&out), &Translator::new("en"), renamed);
}

#[test]
fn ac_02_d_env_renamed_follows_lang_vi() {
    let f = files();
    let renamed = engine_reports(&[&f.env, &f.env]).remove(1).warnings;
    let ws = empty_workspace();
    assert_exit(&cli_import(&f.env, ws.path(), &[]), 0);
    let out = cli_import(&f.env, ws.path(), &["--lang", "vi"]);
    assert_exit(&out, 0);
    let (vi, en) = (Translator::new("vi"), Translator::new("en"));
    for w in &renamed {
        assert_ne!(
            vi.diagnostic(w),
            en.diagnostic(w),
            "vi and en differ for {}",
            w.code
        );
    }
    assert_has_all(&stderr_of(&out), &vi, &renamed);
}

// ---------- AC-02.e: existing global kept ----------

#[test]
fn ac_02_e_existing_global_prints_global_exists_translated() {
    let f = files();
    let kept = engine_reports(&[&f.globals, &f.globals]).remove(1).warnings;
    assert!(
        codes(&kept).contains(&"import.global_exists"),
        "the engine keeps the existing baseUrl: {kept:?}"
    );

    let ws = empty_workspace();
    assert_exit(&cli_import(&f.globals, ws.path(), &[]), 0);
    let out = cli_import(&f.globals, ws.path(), &[]);
    assert_exit(&out, 0);
    assert_has_all(&stderr_of(&out), &Translator::new("en"), &kept);
}

// ---------- AC-07.g: plaintext credential found at commit ----------

#[test]
fn ac_07_g_plaintext_credential_prints_secret_plaintext_translated() {
    let f = files();
    let report = engine_reports(&[&f.leaky]).remove(0).warnings;
    assert!(
        codes(&report).contains(&"secret.plaintext"),
        "the engine reports the literal bearer token: {report:?}"
    );

    let ws = empty_workspace();
    let out = cli_import(&f.leaky, ws.path(), &[]);
    assert_exit(&out, 0);
    assert_has_all(&stderr_of(&out), &Translator::new("en"), &report);
}

// ---------- AC-13.b: --dry-run prints only the preview's warnings ----------

#[test]
fn ac_13_b_dry_run_prints_only_preview_warnings_for_plaintext() {
    let f = files();
    let preview = engine_preview_warnings(&[], &f.leaky);
    let report = engine_reports(&[&f.leaky]).remove(0).warnings;
    let commit_only: Vec<Diagnostic> = report
        .into_iter()
        .filter(|w| !preview.contains(w))
        .collect();
    assert!(!commit_only.is_empty(), "the commit adds secret.plaintext");

    let ws = empty_workspace();
    let before = snapshot(ws.path());
    let out = cli_import(&f.leaky, ws.path(), &["--dry-run"]);
    assert_exit(&out, 0);
    let err = stderr_of(&out);
    let t = Translator::new("en");
    assert_has_all(&err, &t, &preview);
    assert_has_none(&err, &t, &commit_only);
    assert_eq!(snapshot(ws.path()), before, "--dry-run writes nothing");
}

/// The rename of an environment is known when previewing, so `--dry-run` prints it too.
#[test]
fn ac_13_b_dry_run_prints_env_renamed_and_writes_nothing() {
    let f = files();
    let preview = engine_preview_warnings(&[&f.env], &f.env);
    assert!(
        codes(&preview).contains(&"import.env_renamed"),
        "the preview has import.env_renamed: {preview:?}"
    );

    let ws = empty_workspace();
    assert_exit(&cli_import(&f.env, ws.path(), &[]), 0);
    let before = snapshot(ws.path());
    let out = cli_import(&f.env, ws.path(), &["--dry-run"]);
    assert_exit(&out, 0);
    let err = stderr_of(&out);
    let t = Translator::new("en");
    assert_has_all(&err, &t, &preview);
    assert_eq!(snapshot(ws.path()), before, "--dry-run writes nothing");
}
