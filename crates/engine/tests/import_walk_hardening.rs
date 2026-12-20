//! Hardened walk of Bruno folders and unreadable folders: inside a Bruno collection
//! only `bruno.json` and non-ignored `.bru` files are read, other files are listed by
//! name only, entries are opened without following links or blocking, unreadable
//! subfolders become warnings, and an unreadable input folder still names its source.
//!
//! | Clause (converge round 1)                                          | Test |
//! |--------------------------------------------------------------------|------|
//! | non-`.bru` file listed by name only → `not_bru` (size not checked) | large_non_bru_file_is_only_not_bru |
//! | non-`.bru` files do not count toward the batch size                | non_bru_files_do_not_count_toward_batch_size |
//! | `ignore` applied during the walk (not counted toward 200 files)    | ignored_folder_does_not_count_toward_file_limit |
//! | ignored `.bru` never read nor imported                             | ignored_bru_is_not_imported |
//! | non-`.bru` file never opened                                       | unreadable_non_bru_file_does_not_fail_source |
//! | `.bru` over 50 MB not read nor imported                            | oversize_bru_not_imported |
//! | open never blocks: FIFO `.bru` not opened nor imported             | fifo_bru_never_opened |
//! | open never follows links: symlinked `.bru` not imported            | symlinked_bru_not_followed |
//! | unreadable Bruno subfolder → `import.file_skipped`                 | unreadable_bruno_subfolder_is_file_skipped |
//! | unreadable input folder → source error carrying the folder's name  | unreadable_input_folder_error_is_named |
//! | remaining-budget read cap                                          | internal, not observable; spec says no test |

#![cfg(unix)]
#![allow(clippy::disallowed_methods)]

#[path = "import_batch_support/hardening.rs"]
mod hardening;
use crate::import_batch_support;

use std::fs;
use std::path::Path;

use hardening::*;
use import_batch_support::*;

const FILE_LIMIT: u64 = 52_428_800;

#[tokio::test]
async fn large_non_bru_file_is_only_not_bru() {
    let (_tmp, auth) = auth_dir();
    sparse(&auth.join("assets/demo.mp4"), 60 * 1024 * 1024);
    let s = auth_source(&auth).await;
    let found = skipped(&s.warnings);
    let want = pairs(&[("assets/demo.mp4", "not_bru")])[0].clone();
    assert!(found.contains(&want), "{found:?}");
}

#[tokio::test]
async fn non_bru_files_do_not_count_toward_batch_size() {
    let (_tmp, auth) = auth_dir();
    // 5 × 45 MiB = 225 MiB, over the 200 MiB batch limit if they were counted.
    for i in 0..5 {
        sparse(&auth.join(format!("files/sample{i}.bin")), 45 * 1024 * 1024);
    }
    let s = auth_source(&auth).await;
    let found = skipped(&s.warnings);
    for i in 0..5 {
        let want = (format!("files/sample{i}.bin"), "not_bru".to_string());
        assert!(found.contains(&want), "{found:?}");
    }
}

/// Rewrites `auth/bruno.json` so that `dist` is ignored too.
fn ignore_dist(auth: &Path) {
    let json = r#"{"version":"1","name":"Auth","type":"collection","ignore":["node_modules",".git","dist"]}"#;
    fs::write(auth.join("bruno.json"), json).unwrap();
}

#[tokio::test]
async fn ignored_folder_does_not_count_toward_file_limit() {
    let (_tmp, auth) = auth_dir();
    ignore_dist(&auth);
    let dist = auth.join("dist");
    fs::create_dir_all(&dist).unwrap();
    for i in 0..250 {
        fs::write(dist.join(format!("chunk{i:03}.bru")), request_bru("Chunk")).unwrap();
    }
    let (fx, _ws) = empty_ws(&store()).await;
    let walk = fx.engine.import_preview_paths(vec![auth]).await;
    let batch = walk.unwrap_or_else(|e| panic!("ignored folder counted: {e:?}"));
    assert!(source(&batch, "auth").error.is_none());
}

#[tokio::test]
async fn ignored_bru_is_not_imported() {
    let (_tmp, auth) = auth_dir();
    ignore_dist(&auth);
    fs::create_dir_all(auth.join("dist")).unwrap();
    fs::write(auth.join("dist/extra.bru"), request_bru("Extra")).unwrap();
    let nodes = import_all(&auth).await;
    assert!(imported(&nodes, "Login"), "{nodes:#?}");
    assert!(!imported(&nodes, "Extra"), "{nodes:#?}");
}

#[tokio::test]
async fn unreadable_non_bru_file_does_not_fail_source() {
    let (_tmp, auth) = auth_dir();
    let secret = auth.join("secret.txt");
    fs::write(&secret, "do not read").unwrap();
    lock_file(&secret);
    let s = auth_source(&auth).await;
    let found = skipped(&s.warnings);
    let want = pairs(&[("secret.txt", "not_bru")])[0].clone();
    assert!(found.contains(&want), "{found:?}");
}

#[tokio::test]
async fn oversize_bru_not_imported() {
    let (_tmp, auth) = auth_dir();
    // A valid request followed by zeros up to just past the 50 MB cap.
    let huge = auth.join("huge.bru");
    fs::write(&huge, request_bru("Huge")).unwrap();
    let file = fs::OpenOptions::new().write(true).open(&huge).unwrap();
    file.set_len(FILE_LIMIT + 1).unwrap();
    // Either a source error or a per-file skip is fine: the request never lands.
    let nodes = import_all(&auth).await;
    assert!(!imported(&nodes, "Huge"), "{nodes:#?}");
}

#[tokio::test]
async fn fifo_bru_never_opened() {
    let (_tmp, auth) = auth_dir();
    let before = total_requests(&import_all(&auth).await);
    let fifo = auth.join("x.bru");
    let status = std::process::Command::new("mkfifo").arg(&fifo).status();
    assert!(status.unwrap().success(), "mkfifo {}", fifo.display());
    // `import_all` panics if the preview does not return within the hang guard.
    let after = total_requests(&import_all(&auth).await);
    assert!(after <= before, "FIFO imported: {after} > {before}");
}

#[tokio::test]
async fn symlinked_bru_not_followed() {
    let (tmp, auth) = auth_dir();
    let outside = tmp.path().join("outside.bru");
    fs::write(&outside, request_bru("Outside")).unwrap();
    std::os::unix::fs::symlink(&outside, auth.join("link.bru")).unwrap();
    let nodes = import_all(&auth).await;
    assert!(!imported(&nodes, "Outside"), "{nodes:#?}");
}

#[tokio::test]
async fn unreadable_bruno_subfolder_is_file_skipped() {
    let (_tmp, auth) = auth_dir();
    let private = auth.join("private");
    fs::create_dir_all(&private).unwrap();
    fs::write(private.join("hidden.bru"), request_bru("Hidden")).unwrap();
    lock_dir(&private);
    let batch = auth_preview(&auth).await;
    set_mode(&private, 0o755);
    auth_of(&batch);
    let all: Vec<_> = batch_warnings(&batch).into_iter().cloned().collect();
    let found = skipped(&all);
    assert!(
        found.iter().any(|(file, _)| file.ends_with("private")),
        "{found:?}"
    );
}

#[tokio::test]
async fn unreadable_input_folder_error_is_named() {
    let tmp = tempfile::tempdir().unwrap();
    let locked = tmp.path().join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("swagger.json"), SWAGGER_JSON).unwrap();
    lock_dir(&locked);
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = bounded(&fx, &locked).await;
    set_mode(&locked, 0o755);
    assert_eq!(batch.sources.len(), 1, "{:?}", batch.sources);
    let s = &batch.sources[0];
    assert!(s.error.is_some(), "{s:?}");
    assert_eq!(s.name, "locked");
}
