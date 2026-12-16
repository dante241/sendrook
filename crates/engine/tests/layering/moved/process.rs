//! Process spawning leaves the engine for sendrook-process.

use std::collections::BTreeSet;

use super::super::{allowed, cargo_metadata, package};
use super::common::{code, read, repo_root, rust_files};

/// `sendrook-process` is an L2 crate with no `sendrook-*` dependency, and
/// `allowed()` gives it none.
#[test]
fn moved_process_has_no_internal_deps() {
    let meta = cargo_metadata(true);
    let internal: BTreeSet<&str> = package(&meta, "sendrook-process")["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .filter(|d| d["kind"].is_null())
        .filter_map(|d| d["name"].as_str())
        .filter(|n| n.starts_with("sendrook-"))
        .collect();
    assert!(
        internal.is_empty(),
        "sendrook-process must not depend on sendrook-* crates: {internal:?}"
    );
    assert_eq!(
        allowed().get("sendrook-process"),
        Some(&BTreeSet::new()),
        "allowed()[\"sendrook-process\"]"
    );
}

/// The engine may depend on the process crate.
#[test]
fn moved_process_is_allowed_for_the_engine() {
    assert!(
        allowed()
            .get("sendrook-engine")
            .is_some_and(|deps| deps.contains("sendrook-process")),
        "allowed()[\"sendrook-engine\"] must contain sendrook-process"
    );
}

/// `ARCHITECTURE.md` lists the crate in layer L2 with no allowed dependency.
#[test]
fn moved_process_is_an_l2_row_of_the_architecture_table() {
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|')
                .nth(1)
                .is_some_and(|c| c.trim().trim_matches('`') == "sendrook-process")
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-process row");
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    assert_eq!(
        cells.get(2),
        Some(&"L2"),
        "layer of sendrook-process: {row}"
    );
    assert_eq!(
        cells.get(3),
        Some(&"—"),
        "allowed dependencies of sendrook-process: {row}"
    );
}

/// The manifest inherits its package metadata from the workspace, and the
/// workspace declares the crate as a dependency key.
#[test]
fn moved_process_manifest_inherits_the_workspace_package_fields() {
    let manifest = read("crates/process/Cargo.toml");
    for field in [
        "version",
        "edition",
        "rust-version",
        "license",
        "repository",
    ] {
        let line = format!("{field}.workspace = true");
        assert!(
            manifest.lines().any(|l| l.trim() == line),
            "crates/process/Cargo.toml must set `{line}`"
        );
    }
    assert!(
        read("Cargo.toml")
            .contains(r#"sendrook-process = { path = "crates/process", version = "0.1.0" }"#),
        "[workspace.dependencies] must declare sendrook-process"
    );
}

/// External dependencies: `libc` on unix targets and `tokio` with its
/// `process` feature.
#[test]
fn moved_process_external_dependencies() {
    let meta = cargo_metadata(true);
    let deps = package(&meta, "sendrook-process")["dependencies"]
        .as_array()
        .expect("dependencies array");
    let normal = |name: &str| {
        deps.iter()
            .find(|d| d["name"] == name && d["kind"].is_null())
    };
    let libc = normal("libc").expect("sendrook-process depends on libc");
    assert!(
        libc["target"].as_str().is_some_and(|t| t.contains("unix")),
        "libc is a unix-only dependency of sendrook-process: {libc}"
    );
    let tokio = normal("tokio").expect("sendrook-process depends on tokio");
    assert!(
        tokio["features"]
            .as_array()
            .expect("features array")
            .iter()
            .any(|f| f == "process"),
        "sendrook-process enables tokio's `process` feature"
    );
}

/// The process crate is the one place allowed to call `Command::new`, and the
/// spawn lock is its own `static SPAWN_LOCK: Mutex<()>`.
#[test]
fn moved_process_lib_allows_command_new_and_owns_the_spawn_lock() {
    let src = repo_root().join("crates/process/src");
    let lib = code(&read("crates/process/src/lib.rs"));
    assert!(
        lib.contains("#![allow(clippy::disallowed_methods)]"),
        "crates/process/src/lib.rs must carry `#![allow(clippy::disallowed_methods)]`"
    );
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let lock = regex::Regex::new(r"\bstatic\s+SPAWN_LOCK\s*:\s*(?:std::sync::)?Mutex<\(\)>")
        .expect("lock regex");
    assert!(
        files.iter().any(|p| lock.is_match(&code(
            &std::fs::read_to_string(p).expect("read process source")
        ))),
        "crates/process/src must declare `static SPAWN_LOCK: Mutex<()>`"
    );
}
