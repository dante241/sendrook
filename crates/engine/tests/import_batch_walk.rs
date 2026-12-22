//! Walking the paths of a batch: per-source errors, file and size limits checked
//! before reading, empty input, symlinks and non-regular entries never followed or
//! opened, and how files in a scanned folder are classified.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-07.f | broken_large_and_missing_files_are_source_errors |
//! | AC-07.g | too_many_files_refused_pending_kept |
//! | AC-07.h | no_paths_is_no_sources_unknown_only_folder_is_warnings |
//! | AC-07.o | symlinks_never_followed_one_warning_each |
//! | AC-07.p | scanned_folder_errors_versus_skipped_files |
//! | AC-07.q | fifo_never_opened |
//! | AC-07.r | batch_over_limit_refused_before_reading_pending_kept |
#![allow(clippy::disallowed_methods)]

use crate::import_batch_support;

use std::collections::BTreeMap;
use std::fs;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::time::Duration;

use import_batch_support::*;
use sendrook_model::ImportBatch;
#[cfg(unix)]
use sendrook_model::ParentRef;

const FILE_LIMIT: u64 = 52_428_800;
#[cfg(unix)]
const HANG: Duration = Duration::from_secs(20);

/// Code and detail of the failed source `name` (which has no format).
fn error_of(batch: &ImportBatch, name: &str) -> (String, BTreeMap<String, String>) {
    let s = source(batch, name);
    assert_eq!(s.format, None, "{s:?}");
    let e = s
        .error
        .as_ref()
        .unwrap_or_else(|| panic!("no error: {s:?}"));
    (e.code.clone(), e.detail.clone())
}

/// Commits the still-pending `old` batch (proves a refused preview kept it).
#[cfg(unix)]
async fn old_still_commits(fx: &Fx, old: &ImportBatch) {
    let rev = fx.revision().await;
    fx.engine
        .import_commit(old.id, ParentRef::Workspace, all_keys(old), rev)
        .await
        .unwrap_or_else(|e| panic!("pending batch lost: {e:?}"));
}

/// `preview(path)` that fails instead of hanging.
#[cfg(unix)]
async fn bounded(fx: &Fx, path: PathBuf) -> ImportBatch {
    let paths = [path];
    let walk = tokio::time::timeout(HANG, preview(fx, &paths));
    walk.await.expect("preview did not finish")
}

#[tokio::test]
async fn broken_large_and_missing_files_are_source_errors() {
    let (tmp, drop) = drop_dir();
    let broken = tmp.path().join("broken.json");
    fs::write(&broken, "{\n  \"info\": {\n    \"name\": ,\n").unwrap();
    let big = tmp.path().join("big.json");
    sparse(&big, FILE_LIMIT + 1);
    let missing = tmp.path().join("missing.json");
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[broken, big, missing, drop.join("swagger.json")]).await;
    assert_eq!(batch.sources.len(), 4);
    assert_eq!(error_of(&batch, "broken.json").0, "import.json");
    let (code, detail) = error_of(&batch, "big.json");
    assert_eq!(code, "import.too_large");
    assert_eq!(detail.get("limit").map(String::as_str), Some("52428800"));
    let (code, detail) = error_of(&batch, "missing.json");
    assert_eq!(code, "import.unreadable");
    assert!(detail.contains_key("path"), "{detail:?}");
    assert!(source(&batch, "swagger.json").error.is_none());
}

/// Makes `path` unreadable, so any read of it fails.
#[cfg(unix)]
fn lock(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    assert!(fs::read(path).is_err(), "{} still readable", path.display());
}

/// The error of previewing `dir`, which must come back promptly.
#[cfg(unix)]
async fn refused(fx: &Fx, dir: PathBuf) -> sendrook_engine::EngineError {
    let walk = tokio::time::timeout(HANG, fx.engine.import_preview_paths(vec![dir]));
    err_of(walk.await.expect("preview did not finish"))
}

#[cfg(unix)]
#[tokio::test]
async fn too_many_files_refused_pending_kept() {
    let (tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let old = preview(&fx, &[drop.join("swagger.json")]).await;
    let crowd = tmp.path().join("crowd");
    fs::create_dir_all(&crowd).unwrap();
    for i in 0..201 {
        fs::write(crowd.join(format!("f{i:03}.json")), "{}").unwrap();
    }
    lock(&crowd.join("f000.json"));
    let e = refused(&fx, crowd).await;
    assert_eq!(e.code(), "import.too_many_files");
    assert_eq!(e.args().get("limit").map(String::as_str), Some("200"));
    old_still_commits(&fx, &old).await;
}

#[tokio::test]
async fn no_paths_is_no_sources_unknown_only_folder_is_warnings() {
    let tmp = tempfile::tempdir().unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let e = err_of(fx.engine.import_preview_paths(vec![]).await);
    assert_eq!(e.code(), "import.no_sources");
    let odd = tmp.path().join("odd");
    fs::create_dir_all(&odd).unwrap();
    fs::write(odd.join("a.txt"), "hello").unwrap();
    fs::write(odd.join("b.txt"), "world").unwrap();
    let batch = preview(&fx, &[odd]).await;
    assert!(batch.sources.is_empty(), "{:?}", batch.sources);
    let want = pairs(&[("a.txt", "unknown_format"), ("b.txt", "unknown_format")]);
    assert_eq!(skipped(&batch.warnings), want);
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_never_followed_one_warning_each() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("links");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("swagger.json"), SWAGGER_JSON).unwrap();
    std::os::unix::fs::symlink(&dir, dir.join("loop")).unwrap();
    std::os::unix::fs::symlink(dir.join("swagger.json"), dir.join("link.json")).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = bounded(&fx, dir).await;
    let names: Vec<&str> = batch.sources.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["swagger.json"]);
    let want = pairs(&[("link.json", "symlink"), ("loop", "symlink")]);
    assert_eq!(skipped(&batch.warnings), want);
}

#[tokio::test]
async fn scanned_folder_errors_versus_skipped_files() {
    let tmp = tempfile::tempdir().unwrap();
    let mixed = tmp.path().join("mixed");
    fs::create_dir_all(&mixed).unwrap();
    let bad_bru = "meta {\n  name: Bad\n}\n\nget {\n  url: x\n";
    fs::write(mixed.join("bad.bru"), bad_bru).unwrap();
    sparse(&mixed.join("big.yaml"), FILE_LIMIT + 1);
    fs::write(mixed.join("cut.json"), "{\"info\":").unwrap();
    fs::write(mixed.join("empty.json"), "").unwrap();
    fs::write(mixed.join("notes.txt"), "hello").unwrap();
    fs::write(mixed.join("old.json"), r#"{"swagger":"1.2"}"#).unwrap();
    fs::write(mixed.join("readme.md"), "a: b: c").unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[mixed]).await;
    let errors: Vec<(String, String)> = batch
        .sources
        .iter()
        .map(|s| (s.name.clone(), error_of(&batch, &s.name).0))
        .collect();
    let want = pairs(&[
        ("bad.bru", "import.bru_syntax"),
        ("big.yaml", "import.too_large"),
        ("cut.json", "import.json"),
        ("old.json", "import.unsupported_version"),
    ]);
    assert_eq!(errors, want);
    let want = pairs(&[
        ("empty.json", "empty"),
        ("notes.txt", "unknown_format"),
        ("readme.md", "unknown_format"),
    ]);
    assert_eq!(skipped(&batch.warnings), want);
}

#[cfg(unix)]
fn mkfifo(path: &std::path::Path) {
    let status = std::process::Command::new("mkfifo").arg(path).status();
    assert!(status.unwrap().success(), "mkfifo {}", path.display());
}

#[cfg(unix)]
#[tokio::test]
async fn fifo_never_opened() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("pipes");
    fs::create_dir_all(&dir).unwrap();
    let fifo: PathBuf = dir.join("pipe.json");
    mkfifo(&fifo);
    let (fx, _ws) = empty_ws(&store()).await;
    let in_dir = bounded(&fx, dir).await;
    let want = pairs(&[("pipe.json", "not_regular")]);
    assert_eq!(skipped(&in_dir.warnings), want);
    let direct = bounded(&fx, fifo).await;
    assert_eq!(direct.sources.len(), 1);
    let e = direct.sources[0].error.as_ref().expect("FIFO input fails");
    assert_eq!(e.code, "import.unreadable");
    assert!(e.detail.contains_key("path"), "{e:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn batch_over_limit_refused_before_reading_pending_kept() {
    let (tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let old = preview(&fx, &[drop.join("swagger.json")]).await;
    let heavy = tmp.path().join("heavy");
    for i in 0..5 {
        sparse(&heavy.join(format!("h{i}.json")), 47_185_920);
    }
    lock(&heavy.join("h0.json"));
    let e = refused(&fx, heavy).await;
    assert_eq!(e.code(), "import.batch_too_large");
    assert_eq!(e.args().get("limit").map(String::as_str), Some("209715200"));
    old_still_commits(&fx, &old).await;
}
