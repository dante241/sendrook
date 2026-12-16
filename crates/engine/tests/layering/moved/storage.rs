//! Persistence leaves the engine for sendrook-storage.

use std::collections::BTreeSet;

use super::super::{FORBIDDEN_IN_PURE, allowed, cargo_metadata, package};
use super::common::{code, read, repo_root, rust_files};

fn normal_internal_deps<'a>(meta: &'a serde_json::Value, pkg: &str) -> BTreeSet<&'a str> {
    package(meta, pkg)["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .filter(|d| d["kind"].is_null())
        .filter_map(|d| d["name"].as_str())
        .filter(|n| n.starts_with("sendrook-"))
        .collect()
}

/// The crate is renamed: package `sendrook-storage` with lib `sendrook_storage`,
/// no `sendrook-store` package is left, and the engine depends on the new name.
#[test]
fn moved_storage_replaces_store() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    assert!(
        packages.iter().all(|p| p["name"] != "sendrook-store"),
        "the workspace must not contain a sendrook-store package"
    );
    let storage = package(&meta, "sendrook-storage");
    assert!(
        storage["targets"]
            .as_array()
            .expect("targets array")
            .iter()
            .any(|t| t["kind"]
                .as_array()
                .is_some_and(|k| k.iter().any(|k| k == "lib"))
                && t["name"] == "sendrook_storage"),
        "sendrook-storage must expose the lib target sendrook_storage"
    );
    let engine = normal_internal_deps(&meta, "sendrook-engine");
    assert!(
        engine.contains("sendrook-storage") && !engine.contains("sendrook-store"),
        "sendrook-engine must depend on sendrook-storage, not sendrook-store: {engine:?}"
    );
}

/// `allowed()` knows the new name only: storage reaches the model (and later
/// the workspace crate), the engine may use it, and storage must not reach tokio.
#[test]
fn moved_storage_layering_matrix_uses_the_new_name() {
    let allowed = allowed();
    assert!(
        !allowed.contains_key("sendrook-store"),
        "allowed() must not keep a sendrook-store entry"
    );
    let deps = allowed
        .get("sendrook-storage")
        .expect("allowed() has a sendrook-storage entry");
    assert!(
        deps.contains("sendrook-model")
            && deps.is_subset(&BTreeSet::from(["sendrook-model", "sendrook-workspace"])),
        "allowed()[\"sendrook-storage\"] must be {{sendrook-model}}: {deps:?}"
    );
    assert!(
        allowed
            .get("sendrook-engine")
            .is_some_and(|d| d.contains("sendrook-storage") && !d.contains("sendrook-store")),
        "allowed()[\"sendrook-engine\"] must name sendrook-storage, not sendrook-store"
    );
    assert!(
        FORBIDDEN_IN_PURE.contains(&("sendrook-storage", "tokio")),
        "FORBIDDEN_IN_PURE must contain (\"sendrook-storage\", \"tokio\")"
    );
    assert!(
        FORBIDDEN_IN_PURE
            .iter()
            .all(|(c, _)| *c != "sendrook-store"),
        "FORBIDDEN_IN_PURE must not mention sendrook-store"
    );
    let meta = cargo_metadata(true);
    let actual = normal_internal_deps(&meta, "sendrook-storage");
    assert!(
        actual.iter().all(|d| deps.contains(d)),
        "sendrook-storage depends on sendrook-* crates outside allowed(): {actual:?}"
    );
}

/// `ARCHITECTURE.md` lists `sendrook-storage` in layer L2 depending on the
/// model, and has no `sendrook-store` row.
#[test]
fn moved_storage_is_an_l2_row_of_the_architecture_table() {
    let doc = read("ARCHITECTURE.md");
    let first_cell = |l: &str| {
        l.split('|')
            .nth(1)
            .map(|c| c.trim().trim_matches('`').to_owned())
    };
    assert!(
        doc.lines()
            .all(|l| first_cell(l).as_deref() != Some("sendrook-store")),
        "ARCHITECTURE.md must not keep a sendrook-store row"
    );
    let row = doc
        .lines()
        .find(|l| first_cell(l).as_deref() == Some("sendrook-storage"))
        .expect("ARCHITECTURE.md crate table has a sendrook-storage row");
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    assert_eq!(
        cells.get(2),
        Some(&"L2"),
        "layer of sendrook-storage: {row}"
    );
    assert!(
        cells.get(3).is_some_and(|c| c.contains("sendrook-model")),
        "allowed dependencies of sendrook-storage: {row}"
    );
}

/// The manifest lives at `crates/storage/Cargo.toml` and the workspace
/// dependency key is renamed.
#[test]
fn moved_storage_manifest_and_workspace_key() {
    let meta = cargo_metadata(true);
    let manifest = package(&meta, "sendrook-storage")["manifest_path"]
        .as_str()
        .expect("manifest_path");
    assert!(
        std::path::Path::new(manifest).ends_with(std::path::Path::new("crates/storage/Cargo.toml")),
        "sendrook-storage manifest must be crates/storage/Cargo.toml: {manifest}"
    );
    let root = read("Cargo.toml");
    let key = |name: &str| {
        regex::Regex::new(&format!(r"(?m)^\s*{name}\s*="))
            .expect("key regex")
            .is_match(&root)
    };
    assert!(
        key("sendrook-storage"),
        "[workspace.dependencies] must declare sendrook-storage"
    );
    assert!(
        !key("sendrook-store"),
        "[workspace.dependencies] must not keep the sendrook-store key"
    );
}

/// The history error codes are unchanged by the rename.
#[test]
fn moved_storage_keeps_the_history_error_codes() {
    let mut files = Vec::new();
    rust_files(&repo_root().join("crates/storage/src"), &mut files);
    let sources: String = files
        .iter()
        .map(|p| code(&std::fs::read_to_string(p).expect("read storage source")))
        .collect();
    for c in ["history.unavailable", "history.too_new", "history.io"] {
        assert!(
            sources.contains(&format!("\"{c}\"")),
            "crates/storage/src must still produce the code {c}"
        );
    }
}
