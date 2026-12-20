//! AC-08.a/b: only the engine depends on `sendrook-template`, which stays pure
//! (no tokio/rand/getrandom/uuid/workspace/http), checked through `cargo metadata`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::Command;

use serde_json::Value;

use crate::m3::common::repo_root;

fn metadata() -> Value {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(repo_root())
        .args(["metadata", "--format-version", "1"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Package name → names of its normal (non-dev, non-build) dependencies.
fn normal_graph(meta: &Value) -> BTreeMap<String, BTreeSet<String>> {
    let names: BTreeMap<&str, &str> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect();
    let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in meta["resolve"]["nodes"].as_array().unwrap() {
        let name = names[node["id"].as_str().unwrap()].to_string();
        let deps = graph.entry(name).or_default();
        for dep in node["deps"].as_array().unwrap() {
            let normal = dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["kind"].is_null());
            if normal {
                deps.insert(names[dep["pkg"].as_str().unwrap()].to_string());
            }
        }
    }
    graph
}

fn internal(deps: &BTreeSet<String>) -> BTreeSet<String> {
    deps.iter()
        .filter(|d| d.starts_with("sendrook-"))
        .cloned()
        .collect()
}

#[test]
fn ac08_a_only_engine_depends_on_template_which_depends_on_model() {
    let graph = normal_graph(&metadata());
    let template = graph
        .get("sendrook-template")
        .expect("sendrook-template in workspace");
    assert_eq!(
        internal(template),
        BTreeSet::from(["sendrook-model".to_string()])
    );
    assert!(graph["sendrook-engine"].contains("sendrook-template"));
    for adapter in ["sendrook-cli", "sendrook-app"] {
        assert!(
            !graph[adapter].contains("sendrook-template"),
            "{adapter} must not depend on sendrook-template"
        );
    }
    for pkg in [
        "sendrook-model",
        "sendrook-workspace",
        "sendrook-http",
        "sendrook-import",
        "sendrook-i18n",
    ] {
        if let Some(deps) = graph.get(pkg) {
            assert!(!deps.contains("sendrook-template"), "{pkg} → template");
        }
    }

    // The layering test of the engine encodes the same rule.
    let layering = fs::read_to_string(repo_root().join("crates/engine/tests/layering.rs")).unwrap();
    assert!(
        layering.contains("\"sendrook-template\""),
        "layering.rs::allowed lacks the template crate"
    );
}

#[test]
fn ac08_b_template_is_pure() {
    // Per-package resolution: `cargo metadata` unifies features workspace-wide and would
    // attribute other members' features (e.g. model's `gen` → ulid/std → rand) to template.
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(repo_root())
        .args([
            "tree",
            "-p",
            "sendrook-template",
            "-e",
            "normal",
            "--prefix",
            "none",
        ])
        .args(["--format", "{p}"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let deps: BTreeSet<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| *name != "sendrook-template")
        .map(str::to_string)
        .collect();
    for banned in [
        "tokio",
        "rand",
        "getrandom",
        "uuid",
        "sendrook-workspace",
        "sendrook-http",
    ] {
        assert!(
            !deps.contains(banned),
            "sendrook-template pulls {banned}: {deps:?}"
        );
    }
    assert!(
        !deps.iter().any(|d| d.starts_with("tokio-")),
        "sendrook-template pulls a tokio crate: {deps:?}"
    );
}
