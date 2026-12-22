//! AC-07 (walking): per-source errors, file and size limits checked before reading,
//! empty inputs, symlinks and non-regular entries never followed or opened, and how
//! files in a scanned folder are classified.

use std::fs;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::time::Duration;

use sendrook_model::{ImportBatch, ParentRef};

use crate::m4c::common::*;

const FILE_LIMIT: u64 = 52_428_800;

fn error_of(
    batch: &ImportBatch,
    name: &str,
) -> (String, std::collections::BTreeMap<String, String>) {
    let s = source(batch, name);
    assert_eq!(s.format, None, "{s:?}");
    let e = s
        .error
        .as_ref()
        .unwrap_or_else(|| panic!("{name} has no error: {s:?}"));
    (e.code.clone(), e.detail.clone())
}

/// Commits the still-pending `old` batch (proves a failed preview kept it).
async fn old_still_commits(fx: &Fx, old: &ImportBatch) {
    fx.engine
        .import_commit(
            old.id,
            ParentRef::Workspace,
            all_keys(old),
            fx.revision().await,
        )
        .await
        .unwrap_or_else(|e| panic!("pending batch lost: {e:?}"));
}

fn many(dir: &Path, n: usize) {
    fs::create_dir_all(dir).unwrap();
    for i in 0..n {
        fs::write(dir.join(format!("f{i:03}.txt")), "x").unwrap();
    }
}

#[tokio::test]
async fn ac07_f_broken_large_and_missing_files_are_source_errors() {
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

#[tokio::test]
async fn ac07_g_201_regular_files_is_too_many_files_pending_kept() {
    let (tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let old = preview(&fx, &[drop.join("swagger.json")]).await;
    let crowd = tmp.path().join("crowd");
    many(&crowd, 201);
    let e = err_of(fx.engine.import_preview_paths(vec![crowd]).await);
    assert_eq!(e.code(), "import.too_many_files");
    assert_eq!(e.args().get("limit").map(String::as_str), Some("200"));
    old_still_commits(&fx, &old).await;
}

#[tokio::test]
async fn ac07_h_no_paths_is_no_sources_unknown_only_folder_is_warnings() {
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
    assert_eq!(
        skipped(&batch.warnings),
        [
            ("a.txt".to_string(), "unknown_format".to_string()),
            ("b.txt".to_string(), "unknown_format".to_string())
        ]
    );
}

#[cfg(unix)]
#[tokio::test]
async fn ac07_o_symlinks_never_followed_one_warning_each() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("links");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("swagger.json"), SWAGGER_JSON).unwrap();
    std::os::unix::fs::symlink(&dir, dir.join("loop")).unwrap();
    std::os::unix::fs::symlink(dir.join("swagger.json"), dir.join("link.json")).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = tokio::time::timeout(Duration::from_secs(20), preview(&fx, &[dir]))
        .await
        .expect("walk did not finish");
    let names: Vec<&str> = batch.sources.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["swagger.json"]);
    assert_eq!(
        skipped(&batch.warnings),
        [
            ("link.json".to_string(), "symlink".to_string()),
            ("loop".to_string(), "symlink".to_string())
        ]
    );
}

#[tokio::test]
async fn ac07_p_scanned_folder_errors_versus_skipped_files() {
    let tmp = tempfile::tempdir().unwrap();
    let mixed = tmp.path().join("mixed");
    fs::create_dir_all(&mixed).unwrap();
    fs::write(
        mixed.join("bad.bru"),
        "meta {\n  name: Bad\n}\n\nget {\n  url: x\n",
    )
    .unwrap();
    sparse(&mixed.join("big.yaml"), FILE_LIMIT + 1);
    fs::write(mixed.join("cut.json"), "{\"info\":").unwrap();
    fs::write(mixed.join("empty.json"), "").unwrap();
    fs::write(mixed.join("notes.txt"), "hello").unwrap();
    fs::write(mixed.join("old.json"), r#"{"swagger":"1.2"}"#).unwrap();
    fs::write(mixed.join("readme.md"), "a: b: c").unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[mixed]).await;
    let errors: Vec<(&str, String)> = batch
        .sources
        .iter()
        .map(|s| {
            assert_eq!(s.format, None, "{s:?}");
            let code = s.error.as_ref().map(|e| e.code.clone()).unwrap_or_default();
            (s.name.as_str(), code)
        })
        .collect();
    assert_eq!(
        errors,
        [
            ("bad.bru", "import.bru_syntax".to_string()),
            ("big.yaml", "import.too_large".to_string()),
            ("cut.json", "import.json".to_string()),
            ("old.json", "import.unsupported_version".to_string()),
        ]
    );
    assert_eq!(
        skipped(&batch.warnings),
        [
            ("empty.json".to_string(), "empty".to_string()),
            ("notes.txt".to_string(), "unknown_format".to_string()),
            ("readme.md".to_string(), "unknown_format".to_string())
        ]
    );
}

#[cfg(unix)]
fn mkfifo(path: &Path) {
    let status = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success(), "mkfifo {}", path.display());
}

#[cfg(unix)]
#[tokio::test]
async fn ac07_q_fifo_never_opened() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("pipes");
    fs::create_dir_all(&dir).unwrap();
    let fifo: PathBuf = dir.join("pipe.json");
    mkfifo(&fifo);
    let (fx, _ws) = empty_ws(&store()).await;
    let in_dir = tokio::time::timeout(Duration::from_secs(20), preview(&fx, &[dir]))
        .await
        .expect("preview hung on a FIFO");
    assert_eq!(
        skipped(&in_dir.warnings),
        [("pipe.json".to_string(), "not_regular".to_string())]
    );
    let direct = tokio::time::timeout(Duration::from_secs(20), preview(&fx, &[fifo]))
        .await
        .expect("preview hung on a FIFO path");
    assert_eq!(direct.sources.len(), 1);
    let e = direct.sources[0]
        .error
        .as_ref()
        .expect("FIFO input is an error");
    assert_eq!(e.code, "import.unreadable");
    assert!(e.detail.contains_key("path"), "{e:?}");
}

#[tokio::test]
async fn ac07_r_batch_over_200_mib_refused_before_reading() {
    let (tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let old = preview(&fx, &[drop.join("swagger.json")]).await;
    let heavy = tmp.path().join("heavy");
    for i in 0..5 {
        sparse(&heavy.join(format!("h{i}.json")), 47_185_920);
    }
    let e = err_of(fx.engine.import_preview_paths(vec![heavy]).await);
    assert_eq!(e.code(), "import.batch_too_large");
    assert_eq!(e.args().get("limit").map(String::as_str), Some("209715200"));
    old_still_commits(&fx, &old).await;
}
