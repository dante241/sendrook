//! File watcher: debounced batches of changed paths, local-only files ignored.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use sendrook_workspace::watch;

/// A change must be reported within this window.
const WINDOW: Duration = Duration::from_secs(2);

fn names(batch: &[PathBuf]) -> BTreeSet<String> {
    batch
        .iter()
        .filter_map(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect()
}

fn is_ignored(p: &Path) -> bool {
    p.components().any(|c| c.as_os_str() == ".sendrook")
        || p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(".tmp"))
}

fn assert_quiet(rx: &Receiver<Vec<PathBuf>>) {
    if let Ok(batch) = rx.recv_timeout(WINDOW) {
        panic!("unexpected batch: {batch:?}");
    }
}

#[test]
fn ac15_h_changed_file_is_reported_within_two_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("login.req.yaml");
    fs::write(&file, "url: a\n").unwrap();
    let (_handle, rx) = watch(dir.path()).unwrap();

    fs::write(&file, "url: b\n").unwrap();
    let batch = rx.recv_timeout(WINDOW).expect("no batch within 2 s");
    assert!(names(&batch).contains("login.req.yaml"), "{batch:?}");
}

#[test]
fn ac15_h_batches_skip_local_dir_and_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join(".sendrook")).unwrap();
    let (_handle, rx) = watch(dir.path()).unwrap();

    fs::write(dir.path().join(".sendrook").join("local.yaml"), "a: 1\n").unwrap();
    fs::write(dir.path().join(".tmpAbC123"), "partial").unwrap();
    fs::write(dir.path().join("login.req.yaml"), "url: a\n").unwrap();

    let batch = rx.recv_timeout(WINDOW).expect("no batch within 2 s");
    assert!(names(&batch).contains("login.req.yaml"), "{batch:?}");
    assert!(!batch.iter().any(|p| is_ignored(p)), "{batch:?}");
    while let Ok(more) = rx.recv_timeout(WINDOW) {
        assert!(!more.iter().any(|p| is_ignored(p)), "{more:?}");
    }
}

#[test]
fn ac15_f_write_inside_local_dir_emits_no_event() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join(".sendrook")).unwrap();
    let (_handle, rx) = watch(dir.path()).unwrap();

    fs::write(dir.path().join(".sendrook").join("local.yaml"), "a: 1\n").unwrap();
    assert_quiet(&rx);
}

#[test]
fn ac15_g_fifty_files_changed_at_once_give_one_batch() {
    let dir = tempfile::tempdir().unwrap();
    let (_handle, rx) = watch(dir.path()).unwrap();

    let expected: BTreeSet<String> = (0..50).map(|i| format!("r{i}.req.yaml")).collect();
    for name in &expected {
        fs::write(dir.path().join(name), "url: a\n").unwrap();
    }
    let batch = rx.recv_timeout(WINDOW).expect("no batch within 2 s");
    assert!(names(&batch).is_superset(&expected), "{batch:?}");
    assert_quiet(&rx);
}

#[test]
fn dropping_the_handle_stops_watching() {
    let dir = tempfile::tempdir().unwrap();
    let (handle, rx) = watch(dir.path()).unwrap();
    drop(handle);

    fs::write(dir.path().join("login.req.yaml"), "url: a\n").unwrap();
    assert_quiet(&rx);
}
