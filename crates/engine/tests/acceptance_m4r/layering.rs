//! AC-08.g: the `trash` crate is a normal dependency of `sendrook-workspace` only (the
//! infra crate with IO), checked from the outside through `cargo metadata`; its licence
//! passes `cargo deny check licenses`.

use std::collections::BTreeMap;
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

fn metadata() -> Value {
    let out = cargo()
        .args(["metadata", "--format-version", "1", "--offline"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn ac08_g_trash_is_a_dependency_of_sendrook_workspace_only() {
    let meta = metadata();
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
    let mut dependents = vec![];
    for node in meta["resolve"]["nodes"].as_array().unwrap() {
        let name = &names[node["id"].as_str().unwrap()];
        for dep in node["deps"].as_array().unwrap() {
            let normal = dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["kind"].is_null());
            if normal && names[dep["pkg"].as_str().unwrap()] == "trash" {
                dependents.push(name.clone());
            }
        }
    }
    assert_eq!(dependents, vec!["sendrook-workspace".to_string()]);
}

#[test]
fn ac08_g_cargo_deny_licenses_pass_with_trash() {
    let out = cargo().args(["deny", "check", "licenses"]).output();
    let Ok(out) = out else {
        panic!("cargo-deny must be installed for this gate");
    };
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
