//! AC-01.a–c: `sendrook-storage` sits under the engine only, checked from the outside
//! through `cargo metadata` and the manifests; `cargo deny check licenses bans` passes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

fn cargo() -> Command {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cmd.current_dir(workspace_root());
    cmd
}

/// Package names by id, and the normal (non-dev, non-build) dependencies of each package.
fn graph() -> (BTreeMap<String, String>, BTreeMap<String, Vec<String>>) {
    let out = cargo()
        .args(["metadata", "--format-version", "1", "--offline"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta: Value = serde_json::from_slice(&out.stdout).unwrap();
    let names: BTreeMap<String, String> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_owned(),
                p["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let mut deps = BTreeMap::new();
    for node in meta["resolve"]["nodes"].as_array().unwrap() {
        let normal: Vec<String> = node["deps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| {
                d["dep_kinds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|k| k["kind"].is_null())
            })
            .map(|d| d["pkg"].as_str().unwrap().to_owned())
            .collect();
        deps.insert(node["id"].as_str().unwrap().to_owned(), normal);
    }
    (names, deps)
}

fn id_of(names: &BTreeMap<String, String>, name: &str) -> String {
    names
        .iter()
        .find(|(_, n)| *n == name)
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| panic!("package {name} is not in the workspace"))
}

#[test]
fn ac01_a_store_depends_on_model_and_workspace_only_and_never_on_tokio() {
    let (names, deps) = graph();
    let store = id_of(&names, "sendrook-storage");
    let direct: BTreeSet<&str> = deps[&store]
        .iter()
        .map(|d| names[d].as_str())
        .filter(|n| n.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        direct,
        BTreeSet::from(["sendrook-model", "sendrook-workspace"])
    );

    let mut seen = BTreeSet::new();
    let mut stack = vec![store];
    while let Some(id) = stack.pop() {
        if seen.insert(id.clone()) {
            stack.extend(deps[&id].iter().cloned());
        }
    }
    let tree: BTreeSet<&str> = seen.iter().map(|id| names[id].as_str()).collect();
    assert!(!tree.contains("tokio"), "tokio in the store tree: {tree:?}");
}

#[test]
fn ac01_b_only_the_engine_depends_on_store() {
    let (names, deps) = graph();
    let store = id_of(&names, "sendrook-storage");
    let dependents: BTreeSet<&str> = deps
        .iter()
        .filter(|(_, d)| d.contains(&store))
        .map(|(id, _)| names[id].as_str())
        .collect();
    assert_eq!(
        dependents,
        BTreeSet::from([
            "sendrook-ai",
            "sendrook-engine",
            "sendrook-platform",
            "sendrook-test-support"
        ])
    );
}

/// The `[section]` of a TOML text, from its header to the next header.
fn section<'a>(text: &'a str, header: &str) -> &'a str {
    let start = text
        .find(header)
        .unwrap_or_else(|| panic!("no {header} section"));
    let rest = &text[start + header.len()..];
    let end = rest.find("\n[").unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn ac01_c_rusqlite_is_a_bundled_workspace_dependency() {
    let root = std::fs::read_to_string(workspace_root().join("Cargo.toml")).unwrap();
    let deps = section(&root, "[workspace.dependencies]");
    let line = deps
        .lines()
        .find(|l| l.trim_start().starts_with("rusqlite"))
        .expect("rusqlite in [workspace.dependencies]");
    let compact = line.replace(' ', "");
    assert!(compact.contains("default-features=false"), "{line}");
    assert!(compact.contains("\"bundled\""), "{line}");

    let store =
        std::fs::read_to_string(workspace_root().join("crates/storage/Cargo.toml")).unwrap();
    let own = section(&store, "[dependencies]");
    let line = own
        .lines()
        .find(|l| l.trim_start().starts_with("rusqlite"))
        .expect("rusqlite in sendrook-storage [dependencies]");
    let compact = line.replace(' ', "");
    assert!(
        compact.contains("rusqlite.workspace=true") || compact.contains("workspace=true"),
        "{line}"
    );
}

#[test]
fn ac01_c_cargo_deny_licenses_and_bans_pass() {
    let out = cargo().args(["deny", "check", "licenses", "bans"]).output();
    let Ok(out) = out else {
        panic!("cargo-deny must be installed for this gate");
    };
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
