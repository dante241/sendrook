//! Id generation: `MonotonicIds` hands out strictly increasing ids, and no code
//! calls the removed `Id::monotonic` any more.

use std::path::{Path, PathBuf};

use sendrook_model::{Id, MonotonicIds};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n == "target" || n == "node_modules")
            {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn assert_strictly_increasing(ids: &[Id]) {
    for pair in ids.windows(2) {
        assert!(
            pair[0] < pair[1],
            "ids not strictly increasing: {:?} then {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn ac04_d_monotonic_ids_next_strictly_increases_1000_times() {
    let ids = MonotonicIds::default();
    let seq: Vec<Id> = (0..1000).map(|_| ids.next()).collect();
    assert_strictly_increasing(&seq);
}

#[test]
fn ac04_d_each_monotonic_ids_instance_strictly_increases_when_interleaved() {
    let a = MonotonicIds::default();
    let b = MonotonicIds::default();
    let mut seq_a = Vec::new();
    let mut seq_b = Vec::new();
    for _ in 0..500 {
        seq_a.push(a.next());
        seq_b.push(b.next());
    }
    assert_strictly_increasing(&seq_a);
    assert_strictly_increasing(&seq_b);
}

#[test]
fn ac04_d_id_monotonic_is_not_called_anywhere() {
    let root = repo_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("app/src-tauri/src"), &mut files);
    rust_files(&root.join("app/src-tauri/tests"), &mut files);
    let needle = "Id::monotonic(";
    let hits: Vec<String> = files
        .iter()
        .filter(|p| {
            let text = std::fs::read_to_string(p).unwrap_or_default();
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            compact.contains(needle)
        })
        // `/`-separated on every platform, so the self-exclusion below matches.
        .map(|p| {
            let rel = p.strip_prefix(&root).unwrap_or(p);
            rel.to_string_lossy().replace('\\', "/")
        })
        .filter(|p| !p.ends_with("tests/m2_model/ids.rs"))
        .collect();
    assert!(hits.is_empty(), "`Id::monotonic` still called in: {hits:?}");
}
