//! Workspace layering and license policy, checked from the outside through
//! `cargo metadata` and `cargo deny`.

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

fn metadata() -> Value {
    let out = cargo()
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

/// Package name → (normal, non-dev, non-build) dependency names, for the whole
/// resolved graph.
fn normal_graph(meta: &Value) -> (BTreeMap<String, BTreeSet<String>>, BTreeMap<String, String>) {
    let mut id_to_name = BTreeMap::new();
    for p in meta["packages"].as_array().unwrap() {
        id_to_name.insert(
            p["id"].as_str().unwrap().to_owned(),
            p["name"].as_str().unwrap().to_owned(),
        );
    }
    let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in meta["resolve"]["nodes"].as_array().unwrap() {
        let id = node["id"].as_str().unwrap().to_owned();
        let deps = graph.entry(id).or_default();
        for dep in node["deps"].as_array().unwrap() {
            let normal = dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["kind"].is_null());
            if normal {
                deps.insert(dep["pkg"].as_str().unwrap().to_owned());
            }
        }
    }
    (graph, id_to_name)
}

fn id_of(names: &BTreeMap<String, String>, name: &str) -> String {
    names
        .iter()
        .find(|(_, n)| n.as_str() == name)
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| panic!("package {name} not in workspace"))
}

fn direct_internal(
    graph: &BTreeMap<String, BTreeSet<String>>,
    names: &BTreeMap<String, String>,
    pkg: &str,
) -> BTreeSet<String> {
    graph[&id_of(names, pkg)]
        .iter()
        .map(|id| names[id].clone())
        .filter(|n| n.starts_with("sendrook-"))
        .collect()
}

fn transitive(
    graph: &BTreeMap<String, BTreeSet<String>>,
    names: &BTreeMap<String, String>,
    pkg: &str,
) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![id_of(names, pkg)];
    while let Some(id) = stack.pop() {
        for dep in graph.get(&id).into_iter().flatten() {
            if seen.insert(dep.clone()) {
                stack.push(dep.clone());
            }
        }
    }
    seen.into_iter().map(|id| names[&id].clone()).collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn ac23_a_layering_matrix() {
    let meta = metadata();
    let (graph, names) = normal_graph(&meta);
    let expected = [
        ("sendrook-model", set(&[])),
        ("sendrook-import", set(&["sendrook-model"])),
        ("sendrook-i18n", set(&["sendrook-model"])),
        ("sendrook-template", set(&["sendrook-model"])),
        ("sendrook-storage", set(&["sendrook-model"])),
        ("sendrook-script", set(&["sendrook-model"])),
        // Protocol clients sit beside `sendrook-http` and reuse its transport (M7B D27).
        ("sendrook-grpc", set(&["sendrook-model", "sendrook-http"])),
        ("sendrook-mcp", set(&["sendrook-model", "sendrook-http"])),
        // The MQTT protocol, registered by the composition roots through the platform.
        ("sendrook-proto-mqtt", set(&["sendrook-model"])),
        // Pure SOAP/WSDL crate right above the model, used by the engine only.
        ("sendrook-soap", set(&["sendrook-model"])),
        // Pure OpenAPI spec crate above the importer, used by the engine only.
        ("sendrook-spec", set(&["sendrook-model", "sendrook-import"])),
        // Git reader and command line right above the model, used by the engine only.
        ("sendrook-git", set(&["sendrook-model"])),
        // WASM plugin sandbox right above the model, used by the engine only.
        ("sendrook-plugin", set(&["sendrook-model"])),
        // Child processes are spawned only here; it depends on no Sendrook crate.
        ("sendrook-process", set(&[])),
        (
            "sendrook-engine",
            set(&[
                "sendrook-model",
                "sendrook-workspace",
                "sendrook-http",
                "sendrook-import",
                "sendrook-i18n",
                "sendrook-auth",
                "sendrook-template",
                "sendrook-storage",
                "sendrook-script",
                "sendrook-grpc",
                "sendrook-mcp",
                "sendrook-soap",
                "sendrook-spec",
                "sendrook-git",
                "sendrook-plugin",
                "sendrook-process",
            ]),
        ),
        // OS seams and protocols the composition roots wire in; spawns only through the
        // process crate.
        (
            "sendrook-platform",
            set(&[
                "sendrook-model",
                "sendrook-storage",
                "sendrook-process",
                "sendrook-proto-mqtt",
            ]),
        ),
        (
            "sendrook-cli",
            set(&[
                "sendrook-engine",
                "sendrook-load",
                "sendrook-mcp-server",
                "sendrook-mock",
                "sendrook-model",
                "sendrook-platform",
                "sendrook-report",
            ]),
        ),
        (
            "sendrook-ai",
            set(&[
                "sendrook-engine",
                "sendrook-model",
                "sendrook-http",
                "sendrook-import",
                "sendrook-script",
                "sendrook-mcp",
            ]),
        ),
        ("sendrook-load", set(&["sendrook-engine", "sendrook-model"])),
        (
            "sendrook-mock",
            set(&[
                "sendrook-engine",
                "sendrook-model",
                "sendrook-spec",
                "sendrook-workspace",
            ]),
        ),
        (
            "sendrook-mcp-server",
            set(&[
                "sendrook-engine",
                "sendrook-model",
                "sendrook-mcp",
                "sendrook-http",
                "sendrook-storage",
            ]),
        ),
        (
            "sendrook-monitor",
            set(&["sendrook-engine", "sendrook-model"]),
        ),
        (
            "sendrook-report",
            set(&["sendrook-engine", "sendrook-model"]),
        ),
        (
            "sendrook-app",
            set(&[
                "sendrook-ai",
                "sendrook-engine",
                "sendrook-load",
                "sendrook-mcp-server",
                "sendrook-mock",
                "sendrook-model",
                "sendrook-monitor",
                "sendrook-platform",
                "sendrook-report",
            ]),
        ),
        (
            "sendrook-test-support",
            set(&["sendrook-model", "sendrook-soap", "sendrook-storage"]),
        ),
    ];
    for (pkg, allowed) in expected {
        let actual = direct_internal(&graph, &names, pkg);
        assert!(
            actual.is_subset(&allowed),
            "{pkg} depends on {:?}, allowed {allowed:?}",
            actual.difference(&allowed).collect::<Vec<_>>()
        );
    }
    // The pure layers must at least link the model they build on.
    for pkg in ["sendrook-import", "sendrook-i18n"] {
        assert!(direct_internal(&graph, &names, pkg).contains("sendrook-model"));
    }
}

#[test]
fn ac23_a_pure_crates_have_no_tokio() {
    let meta = metadata();
    let (graph, names) = normal_graph(&meta);
    for pkg in [
        "sendrook-model",
        "sendrook-import",
        "sendrook-i18n",
        "sendrook-script",
        "sendrook-spec",
        "sendrook-git",
        "sendrook-plugin",
    ] {
        let deps = transitive(&graph, &names, pkg);
        assert!(
            !deps.iter().any(|d| d == "tokio" || d.starts_with("tokio-")),
            "{pkg} pulls tokio"
        );
    }
}

#[test]
fn ac23_b_cargo_deny_licenses_and_bans() {
    let root = workspace_root();
    let deny = std::fs::read_to_string(root.join("deny.toml")).unwrap();
    assert!(deny.contains("CC0-1.0"), "deny.toml must allow CC0-1.0");
    assert!(
        !deny
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .any(|l| l.contains("\"BSL-1.0\"")),
        "BSL-1.0 must not be allowed"
    );
    let probe = cargo().args(["deny", "--version"]).output();
    let installed = probe.map(|o| o.status.success()).unwrap_or(false);
    assert!(
        installed,
        "cargo-deny is required for this check (cargo install cargo-deny)"
    );
    let out = cargo()
        .args(["deny", "check", "licenses", "bans"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
