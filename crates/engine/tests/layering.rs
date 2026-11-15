//! Enforces the crate layering rules: dependencies only point downward and
//! the pure `model`, `import` and `i18n` crates stay free of async runtimes.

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
        (
            "sendrook-engine",
            BTreeSet::from([
                "sendrook-model",
                "sendrook-workspace",
                "sendrook-http",
                "sendrook-import",
                "sendrook-i18n",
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
];

#[test]
fn crate_dependencies_follow_layering() {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .expect("cargo metadata runs");
    assert!(output.status.success(), "cargo metadata failed");
    let meta: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid json");

    let allowed = allowed();
    let mut seen = BTreeSet::new();
    let mut violations = Vec::new();

    for pkg in meta["packages"].as_array().expect("packages array") {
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

    assert!(
        violations.is_empty(),
        "layering violations:\n{}",
        violations.join("\n")
    );
}
