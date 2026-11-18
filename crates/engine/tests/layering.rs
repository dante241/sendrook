//! Enforces the crate layering rules: dependencies only point downward and
//! the pure `model`, `template`, `import` and `i18n` crates stay free of async runtimes.

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

/// Allowed `sendrook-*` dependencies for each workspace crate (normal + build deps).
fn allowed() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    BTreeMap::from([
        ("sendrook-model", BTreeSet::new()),
        ("sendrook-workspace", BTreeSet::from(["sendrook-model"])),
        ("sendrook-http", BTreeSet::from(["sendrook-model"])),
        ("sendrook-import", BTreeSet::from(["sendrook-model"])),
        ("sendrook-i18n", BTreeSet::from(["sendrook-model"])),
        ("sendrook-template", BTreeSet::from(["sendrook-model"])),
        (
            "sendrook-engine",
            BTreeSet::from([
                "sendrook-model",
                "sendrook-workspace",
                "sendrook-http",
                "sendrook-import",
                "sendrook-i18n",
                "sendrook-template",
            ]),
        ),
        (
            "sendrook-cli",
            BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        ),
        (
            "sendrook-app",
            BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        ),
    ])
}

/// Third-party crates a pure crate must not depend on.
const FORBIDDEN_IN_PURE: &[(&str, &str)] = &[
    ("sendrook-model", "tokio"),
    ("sendrook-import", "tokio"),
    ("sendrook-i18n", "tokio"),
    ("sendrook-template", "tokio"),
];

/// Crates `sendrook-template` must not reach, directly or transitively (AC-08.b).
const FORBIDDEN_IN_TEMPLATE: &[&str] = &[
    "tokio",
    "rand",
    "getrandom",
    "uuid",
    "sendrook-workspace",
    "sendrook-http",
];

fn cargo_metadata(no_deps: bool) -> serde_json::Value {
    let mut args = vec!["metadata", "--format-version", "1"];
    if no_deps {
        args.push("--no-deps");
    }
    let output = Command::new(env!("CARGO"))
        .args(args)
        .output()
        .expect("cargo metadata runs");
    assert!(output.status.success(), "cargo metadata failed");
    serde_json::from_slice(&output.stdout).expect("valid json")
}

/// Layering violations of a `cargo metadata` package list against `allowed()`.
fn violations(packages: &[serde_json::Value]) -> Vec<String> {
    let allowed = allowed();
    let mut seen = BTreeSet::new();
    let mut violations = Vec::new();

    for pkg in packages {
        let name = pkg["name"].as_str().expect("package name");
        seen.insert(name.to_owned());
        let Some(ok) = allowed.get(name) else {
            violations.push(format!("{name}: crate not in the layering matrix"));
            continue;
        };
        for dep in pkg["dependencies"].as_array().expect("dependencies array") {
            if dep["kind"].as_str() == Some("dev") {
                continue;
            }
            let dep_name = dep["name"].as_str().expect("dependency name");
            if dep_name.starts_with("sendrook-") && !ok.contains(dep_name) {
                violations.push(format!("{name} -> {dep_name} is not allowed"));
            }
            if FORBIDDEN_IN_PURE.contains(&(name, dep_name)) {
                violations.push(format!("{name} must stay pure but depends on {dep_name}"));
            }
        }
    }

    for name in allowed.keys() {
        if !seen.contains(*name) {
            violations.push(format!("{name}: missing from the workspace"));
        }
    }
    violations
}

#[test]
fn crate_dependencies_follow_layering() {
    let meta = cargo_metadata(true);
    let violations = violations(meta["packages"].as_array().expect("packages array"));
    assert!(
        violations.is_empty(),
        "layering violations:\n{}",
        violations.join("\n")
    );
}

// ---- AC-08.a: only the engine may depend on sendrook-template ----

#[test]
fn ac08a_template_allowed_only_for_engine() {
    let allowed = allowed();
    assert_eq!(
        allowed["sendrook-template"],
        BTreeSet::from(["sendrook-model"])
    );
    let users: Vec<_> = allowed
        .iter()
        .filter(|(_, deps)| deps.contains("sendrook-template"))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(users, ["sendrook-engine"]);
}

#[test]
fn ac08a_cli_or_app_depending_on_template_fails_layering() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    for adapter in ["sendrook-cli", "sendrook-app"] {
        let mut tampered = packages.clone();
        let pkg = tampered
            .iter_mut()
            .find(|p| p["name"] == adapter)
            .unwrap_or_else(|| panic!("{adapter} in workspace"));
        pkg["dependencies"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({ "name": "sendrook-template", "kind": null }));
        let found = violations(&tampered);
        let expected = format!("{adapter} -> sendrook-template is not allowed");
        assert!(
            found.contains(&expected),
            "{adapter}: expected `{expected}`, got {found:?}"
        );
    }
}

// ---- AC-08.b: sendrook-template stays pure, transitively ----

/// Normal (non-dev, non-build) dependency closure of `root`, by crate name.
/// Crates in `stop_at` are included but not descended into. `cargo metadata`
/// unifies features across the workspace, so it resolves `sendrook-model` with
/// `gen` (ulid `std` → `rand`/`getrandom`) because engine and others enable it;
/// template itself uses the model without `gen`, so the model is a permitted leaf
/// here and the per-package `cargo tree` check (`ac08_b_template_is_pure`) covers it.
fn normal_closure(meta: &serde_json::Value, root: &str, stop_at: &[&str]) -> BTreeSet<String> {
    let nodes = meta["resolve"]["nodes"].as_array().expect("resolve nodes");
    let name_of = |id: &str| -> String {
        meta["packages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .and_then(|p| p["name"].as_str())
            .expect("package for id")
            .to_owned()
    };
    let root_id = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == root)
        .unwrap_or_else(|| panic!("{root} missing from the workspace"))["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let mut seen = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut stack = vec![root_id];
    while let Some(id) = stack.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let node = nodes
            .iter()
            .find(|n| n["id"] == id.as_str())
            .expect("resolve node");
        for dep in node["deps"].as_array().expect("deps") {
            let normal = dep["dep_kinds"]
                .as_array()
                .expect("dep_kinds")
                .iter()
                .any(|k| k["kind"].is_null());
            if !normal {
                continue;
            }
            let dep_id = dep["pkg"].as_str().expect("dep pkg").to_owned();
            let dep_name = name_of(&dep_id);
            names.insert(dep_name.clone());
            if !stop_at.contains(&dep_name.as_str()) {
                stack.push(dep_id);
            }
        }
    }
    names
}

#[test]
fn ac08b_template_has_no_forbidden_dependencies() {
    let meta = cargo_metadata(false);
    let template = normal_closure(&meta, "sendrook-template", &["sendrook-model"]);
    assert!(
        template.contains("sendrook-model"),
        "sendrook-template must depend on sendrook-model, got {template:?}"
    );
    let bad: Vec<_> = FORBIDDEN_IN_TEMPLATE
        .iter()
        .filter(|f| template.contains(**f))
        .collect();
    assert!(bad.is_empty(), "sendrook-template reaches {bad:?}");

    // The model leaf itself must not bring in runtime/IO crates either (`rand` via
    // the unified `gen` feature is expected here).
    let model = normal_closure(&meta, "sendrook-model", &[]);
    let bad: Vec<_> = ["tokio", "uuid", "sendrook-workspace", "sendrook-http"]
        .iter()
        .filter(|f| model.contains(**f))
        .collect();
    assert!(bad.is_empty(), "sendrook-model reaches {bad:?}");
}
