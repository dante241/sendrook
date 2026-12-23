//! Enforces the crate layering rules: dependencies only point downward and
//! the pure `model`, `template`, `import`, `i18n`, `store` and `script` crates stay free of async runtimes.
#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

#[path = "layering/arch.rs"]
mod arch;
#[path = "layering/cycles.rs"]
mod cycles;
#[path = "layering/m11b.rs"]
mod m11b;
#[path = "layering/m12b.rs"]
mod m12b;
#[path = "layering/m12c.rs"]
mod m12c;
#[path = "layering/m12r.rs"]
mod m12r;
// The data folder tests set settings fields one by one, mirroring the steps they check.
#[allow(clippy::field_reassign_with_default)]
#[path = "layering/moved.rs"]
mod moved;
#[path = "layering/ratchet.rs"]
mod ratchet;
#[path = "layering/spawns.rs"]
mod spawns;
#[path = "layering/statics.rs"]
mod statics;
#[path = "layering/test_binaries.rs"]
mod test_binaries;

// ---- runner window hooks of the engine: signatures pinned by fn-pointer coercion ----

#[test]
fn run_plan_and_run_preflight_have_the_contract_signatures() {
    use sendrook_engine::{Engine, EngineError};
    use sendrook_model::{RunOptions, RunPlan, RunTarget};
    use std::future::Future;

    // Each call compiles only for an `async fn` taking exactly these arguments.
    fn plan<'a, F>(_: fn(&'a Engine, RunTarget) -> F)
    where
        F: Future<Output = Result<RunPlan, EngineError>> + 'a,
    {
    }
    fn preflight<'a, F>(_: fn(&'a Engine, &'a RunTarget, &'a RunOptions) -> F)
    where
        F: Future<Output = Result<(), EngineError>> + 'a,
    {
    }
    plan(Engine::run_plan);
    preflight(Engine::run_preflight);
}

// ---- AC-32.b–c: `boon` validates JSON Schema; a direct dependency of the engine and spec only ----

#[test]
fn ac32_c_boon_is_a_direct_dependency_of_the_engine_and_spec_only() {
    let meta = cargo_metadata(true);
    let users: BTreeSet<&str> = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .filter(|p| {
            p["dependencies"]
                .as_array()
                .expect("dependencies array")
                .iter()
                .any(|d| d["name"] == "boon" && d["kind"].is_null())
        })
        .map(|p| p["name"].as_str().expect("package name"))
        .collect();
    assert_eq!(users, BTreeSet::from(["sendrook-engine", "sendrook-spec"]));
}

// ---- hyper `server` + `http1`: the mock server, the MCP server and the test-support fixtures ----

#[test]
fn only_the_mock_has_a_normal_hyper_dependency_with_server() {
    let meta = cargo_metadata(true);
    let mut users = BTreeSet::new();
    for p in meta["packages"].as_array().expect("packages array") {
        let deps = p["dependencies"].as_array().expect("dependencies array");
        let hyper = deps.iter().find(|d| {
            d["name"] == "hyper"
                && d["kind"].is_null()
                && d["features"]
                    .as_array()
                    .expect("features array")
                    .iter()
                    .any(|f| f == "server")
        });
        if let Some(hyper) = hyper {
            let name = p["name"].as_str().expect("package name");
            assert!(
                hyper["features"]
                    .as_array()
                    .expect("features array")
                    .iter()
                    .any(|f| f == "http1"),
                "{name}: hyper without http1"
            );
            users.insert(name);
        }
    }
    assert_eq!(
        users,
        BTreeSet::from([
            "sendrook-mock",
            "sendrook-test-support",
            "sendrook-mcp-server"
        ])
    );
}

#[test]
fn ac32_b_boon_is_a_workspace_dependency_and_jsonschema_is_absent() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("workspace Cargo.toml");
    let section = manifest
        .split("[workspace.dependencies]")
        .nth(1)
        .expect("[workspace.dependencies] section")
        .split("\n[")
        .next()
        .unwrap();
    assert!(
        section.lines().any(|l| l.trim_start().starts_with("boon")),
        "boon not declared in [workspace.dependencies]"
    );

    let meta = cargo_metadata(false);
    let resolved: BTreeSet<&str> = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .map(|p| p["name"].as_str().expect("package name"))
        .collect();
    assert!(resolved.contains("boon"), "boon not resolved");
    for banned in ["jsonschema", "aws-lc-rs"] {
        assert!(!resolved.contains(banned), "workspace resolves {banned}");
    }
}

#[test]
fn ac32_b_cargo_deny_passes_with_boon_resolved() {
    let meta = cargo_metadata(false);
    let boon = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .any(|p| p["name"] == "boon");
    assert!(boon, "boon not resolved");
    // `cargo deny check licenses bans` over the graph that now holds boon.
    ac22b_cargo_deny_licenses_and_bans_pass();
}

/// Allowed `sendrook-*` dependencies for each workspace crate (normal + build deps).
fn allowed() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    BTreeMap::from([
        ("sendrook-model", BTreeSet::new()),
        ("sendrook-workspace", BTreeSet::from(["sendrook-model"])),
        ("sendrook-auth", BTreeSet::from(["sendrook-model"])),
        (
            "sendrook-http",
            BTreeSet::from(["sendrook-model", "sendrook-auth"]),
        ),
        ("sendrook-import", BTreeSet::from(["sendrook-model"])),
        ("sendrook-i18n", BTreeSet::from(["sendrook-model"])),
        ("sendrook-template", BTreeSet::from(["sendrook-model"])),
        ("sendrook-storage", BTreeSet::from(["sendrook-model"])),
        ("sendrook-script", BTreeSet::from(["sendrook-model"])),
        ("sendrook-soap", BTreeSet::from(["sendrook-model"])),
        ("sendrook-git", BTreeSet::from(["sendrook-model"])),
        ("sendrook-plugin", BTreeSet::from(["sendrook-model"])),
        ("sendrook-process", BTreeSet::new()),
        (
            "sendrook-spec",
            BTreeSet::from(["sendrook-model", "sendrook-import"]),
        ),
        (
            "sendrook-grpc",
            BTreeSet::from(["sendrook-model", "sendrook-http"]),
        ),
        (
            "sendrook-mcp",
            BTreeSet::from(["sendrook-model", "sendrook-http"]),
        ),
        ("sendrook-proto-mqtt", BTreeSet::from(["sendrook-model"])),
        (
            "sendrook-engine",
            BTreeSet::from([
                "sendrook-model",
                "sendrook-workspace",
                "sendrook-http",
                "sendrook-import",
                "sendrook-i18n",
                "sendrook-template",
                "sendrook-auth",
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
        (
            "sendrook-platform",
            BTreeSet::from([
                "sendrook-model",
                "sendrook-storage",
                "sendrook-process",
                "sendrook-proto-mqtt",
            ]),
        ),
        (
            "sendrook-cli",
            BTreeSet::from([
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
            BTreeSet::from([
                "sendrook-engine",
                "sendrook-model",
                "sendrook-http",
                "sendrook-import",
                "sendrook-script",
                "sendrook-mcp",
            ]),
        ),
        (
            "sendrook-load",
            BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        ),
        (
            "sendrook-mock",
            BTreeSet::from([
                "sendrook-engine",
                "sendrook-model",
                "sendrook-spec",
                "sendrook-workspace",
            ]),
        ),
        (
            "sendrook-mcp-server",
            BTreeSet::from([
                "sendrook-engine",
                "sendrook-model",
                "sendrook-mcp",
                "sendrook-http",
                "sendrook-storage",
            ]),
        ),
        (
            "sendrook-monitor",
            BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        ),
        (
            "sendrook-report",
            BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        ),
        (
            "sendrook-app",
            BTreeSet::from([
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
            BTreeSet::from(["sendrook-model", "sendrook-soap", "sendrook-storage"]),
        ),
    ])
}

/// Third-party crates a pure crate must not depend on.
const FORBIDDEN_IN_PURE: &[(&str, &str)] = &[
    ("sendrook-model", "tokio"),
    ("sendrook-import", "tokio"),
    // Postman's `{{var}}` syntax is Sendrook's; the importer copies it verbatim (M4 D1).
    ("sendrook-import", "sendrook-template"),
    ("sendrook-i18n", "tokio"),
    ("sendrook-template", "tokio"),
    ("sendrook-auth", "tokio"),
    ("sendrook-storage", "tokio"),
    ("sendrook-script", "tokio"),
    ("sendrook-soap", "tokio"),
    ("sendrook-spec", "tokio"),
    ("sendrook-git", "tokio"),
    ("sendrook-plugin", "tokio"),
    ("sendrook-proto-mqtt", "tokio"),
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

// ---- AC-22.a: sendrook-auth sits right above the model ----

#[test]
fn ac22a_auth_layering_matrix() {
    let allowed = allowed();
    assert_eq!(allowed["sendrook-auth"], BTreeSet::from(["sendrook-model"]));
    assert_eq!(
        allowed["sendrook-http"],
        BTreeSet::from(["sendrook-model", "sendrook-auth"])
    );
    assert!(allowed["sendrook-engine"].contains("sendrook-auth"));
    let users: Vec<_> = allowed
        .iter()
        .filter(|(_, deps)| deps.contains("sendrook-auth"))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(users, ["sendrook-engine", "sendrook-http"]);
    assert!(FORBIDDEN_IN_PURE.contains(&("sendrook-auth", "tokio")));
}

/// Workspace package list with `dep` added as a normal dependency of `pkg`.
fn tampered(packages: &[serde_json::Value], pkg: &str, dep: &str) -> Vec<serde_json::Value> {
    let mut tampered = packages.to_vec();
    tampered
        .iter_mut()
        .find(|p| p["name"] == pkg)
        .unwrap_or_else(|| panic!("{pkg} in workspace"))["dependencies"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({ "name": dep, "kind": null }));
    tampered
}

#[test]
fn ac22a_cli_or_app_depending_on_auth_fails_layering() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    for adapter in ["sendrook-cli", "sendrook-app"] {
        let found = violations(&tampered(packages, adapter, "sendrook-auth"));
        let expected = format!("{adapter} -> sendrook-auth is not allowed");
        assert!(
            found.contains(&expected),
            "{adapter}: expected `{expected}`, got {found:?}"
        );
    }
}

#[test]
fn ac22a_auth_depending_on_tokio_fails_layering() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    let found = violations(&tampered(packages, "sendrook-auth", "tokio"));
    let expected = "sendrook-auth must stay pure but depends on tokio".to_owned();
    assert!(found.contains(&expected), "got {found:?}");
}

// ---- AC-12.a: sendrook-auth reaches no runtime, IO or banned crypto crate ----

#[test]
fn ac12a_auth_has_no_forbidden_dependencies() {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "sendrook-auth",
            "-e",
            "normal",
            "--prefix",
            "none",
            "--target",
            "all",
        ])
        .output()
        .expect("cargo tree runs");
    assert!(
        output.status.success(),
        "cargo tree -p sendrook-auth failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tree = String::from_utf8_lossy(&output.stdout);
    let names: BTreeSet<&str> = tree
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    assert!(names.contains("sendrook-model"), "tree:\n{tree}");
    let bad: Vec<_> = [
        "tokio",
        "sendrook-http",
        "sendrook-workspace",
        "sendrook-engine",
        "reqwest",
        "aws-lc-rs",
        "openssl-sys",
        "rsa",
    ]
    .into_iter()
    .filter(|f| names.contains(f))
    .collect();
    assert!(bad.is_empty(), "sendrook-auth reaches {bad:?}");
}

// ---- AC-22.b: banned crates absent from the resolved graph ----

#[test]
fn ac22b_banned_crates_absent_from_workspace() {
    let meta = cargo_metadata(false);
    let resolved: BTreeSet<String> = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .map(|p| p["name"].as_str().expect("package name").to_owned())
        .collect();
    let bad: Vec<_> = ["aws-lc-rs", "openssl-sys", "rsa"]
        .into_iter()
        .filter(|f| resolved.contains(*f))
        .collect();
    assert!(bad.is_empty(), "workspace resolves banned crates {bad:?}");

    // `reqwest` only arrives through `tauri` in the desktop shell (pre-M3B);
    // no core crate may reach it (AR-40).
    for core in [
        "sendrook-auth",
        "sendrook-http",
        "sendrook-engine",
        "sendrook-cli",
    ] {
        let closure = normal_closure(&meta, core, &[]);
        assert!(!closure.contains("reqwest"), "{core} reaches reqwest");
    }
}

#[test]
fn ac22b_cargo_deny_licenses_and_bans_pass() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let installed = Command::new(env!("CARGO"))
        .args(["deny", "--version"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !installed {
        eprintln!("SKIPPED ac22b: cargo-deny is not installed (cargo install cargo-deny)");
        return;
    }
    let out = Command::new(env!("CARGO"))
        .current_dir(&root)
        .args(["deny", "check", "licenses", "bans"])
        .output()
        .expect("cargo deny runs");
    assert!(
        out.status.success(),
        "cargo deny check licenses bans failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---- sendrook-storage sits right above the model, used by the engine only ----

fn package<'a>(meta: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("{name} missing from the workspace"))
}

#[test]
fn ac01a_store_depends_only_on_model_and_reaches_no_tokio() {
    let allowed = allowed();
    assert_eq!(
        allowed["sendrook-storage"],
        BTreeSet::from(["sendrook-model"])
    );
    assert!(FORBIDDEN_IN_PURE.contains(&("sendrook-storage", "tokio")));

    let meta = cargo_metadata(false);
    let closure = normal_closure(&meta, "sendrook-storage", &[]);
    assert!(closure.contains("sendrook-model"), "closure: {closure:?}");
    assert!(closure.contains("rusqlite"), "closure: {closure:?}");
    let workspace: Vec<_> = closure
        .iter()
        .filter(|n| n.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        workspace,
        ["sendrook-model"],
        "sendrook-storage reaches {workspace:?}"
    );
    assert!(!closure.contains("tokio"), "sendrook-storage reaches tokio");
}

#[test]
fn ac01a_store_depending_on_tokio_fails_layering() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    let found = violations(&tampered(packages, "sendrook-storage", "tokio"));
    let expected = "sendrook-storage must stay pure but depends on tokio".to_owned();
    assert!(found.contains(&expected), "got {found:?}");
}

#[test]
fn ac01b_only_the_engine_uses_store() {
    let allowed = allowed();
    let users: BTreeSet<_> = allowed
        .iter()
        .filter(|(_, deps)| deps.contains("sendrook-storage"))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(
        users,
        BTreeSet::from([
            "sendrook-engine",
            "sendrook-platform",
            "sendrook-test-support",
            "sendrook-mcp-server"
        ])
    );

    let meta = cargo_metadata(true);
    let engine_uses_store = package(&meta, "sendrook-engine")["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .any(|d| d["name"] == "sendrook-storage" && d["kind"].is_null());
    assert!(
        engine_uses_store,
        "sendrook-engine must depend on sendrook-storage"
    );

    let packages = meta["packages"].as_array().expect("packages array");
    for adapter in ["sendrook-cli", "sendrook-app"] {
        let found = violations(&tampered(packages, adapter, "sendrook-storage"));
        let expected = format!("{adapter} -> sendrook-storage is not allowed");
        assert!(
            found.contains(&expected),
            "{adapter}: expected `{expected}`, got {found:?}"
        );
    }
}

#[test]
fn ac01c_store_uses_bundled_rusqlite_without_default_features() {
    let meta = cargo_metadata(true);
    let rusqlite = package(&meta, "sendrook-storage")["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .find(|d| d["name"] == "rusqlite" && d["kind"].is_null())
        .expect("sendrook-storage depends on rusqlite");
    assert_eq!(rusqlite["uses_default_features"], false, "{rusqlite}");
    let features: Vec<&str> = rusqlite["features"]
        .as_array()
        .expect("features array")
        .iter()
        .filter_map(|f| f.as_str())
        .collect();
    assert!(features.contains(&"bundled"), "features: {features:?}");
}

// ---- AC-04.a: sendrook-script sits right above the model, used by the engine only ----

#[test]
fn ac04a_script_depends_only_on_model_and_reaches_no_tokio() {
    let allowed = allowed();
    assert_eq!(
        allowed["sendrook-script"],
        BTreeSet::from(["sendrook-model"])
    );
    assert!(FORBIDDEN_IN_PURE.contains(&("sendrook-script", "tokio")));

    let meta = cargo_metadata(false);
    let direct: BTreeSet<&str> = package(&meta, "sendrook-script")["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .filter(|d| d["kind"].is_null())
        .map(|d| d["name"].as_str().expect("dependency name"))
        .collect();
    let permitted = BTreeSet::from(["sendrook-model", "rquickjs", "serde", "serde_json"]);
    let extra: Vec<_> = direct.difference(&permitted).collect();
    assert!(
        extra.is_empty(),
        "sendrook-script also depends on {extra:?}"
    );
    assert!(direct.contains("rquickjs"), "direct: {direct:?}");

    let closure = normal_closure(&meta, "sendrook-script", &[]);
    let workspace: Vec<_> = closure
        .iter()
        .filter(|n| n.starts_with("sendrook-") && *n != "sendrook-model")
        .collect();
    assert!(
        workspace.is_empty(),
        "sendrook-script reaches {workspace:?}"
    );
    assert!(!closure.contains("tokio"), "sendrook-script reaches tokio");
}

#[test]
fn ac04a_script_depending_on_tokio_fails_layering() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    let found = violations(&tampered(packages, "sendrook-script", "tokio"));
    let expected = "sendrook-script must stay pure but depends on tokio".to_owned();
    assert!(found.contains(&expected), "got {found:?}");
}

#[test]
fn ac04a_only_the_engine_uses_script() {
    let allowed = allowed();
    let users: Vec<_> = allowed
        .iter()
        .filter(|(_, deps)| deps.contains("sendrook-script"))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(users, ["sendrook-ai", "sendrook-engine"]);

    let meta = cargo_metadata(true);
    let engine_uses_script = package(&meta, "sendrook-engine")["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .any(|d| d["name"] == "sendrook-script" && d["kind"].is_null());
    assert!(
        engine_uses_script,
        "sendrook-engine must depend on sendrook-script"
    );

    let packages = meta["packages"].as_array().expect("packages array");
    for user in [
        "sendrook-cli",
        "sendrook-app",
        "sendrook-workspace",
        "sendrook-http",
    ] {
        let found = violations(&tampered(packages, user, "sendrook-script"));
        let expected = format!("{user} -> sendrook-script is not allowed");
        assert!(
            found.contains(&expected),
            "{user}: expected `{expected}`, got {found:?}"
        );
    }
}

// ---- AC-04.b: rquickjs is a workspace dependency without the `parallel` feature ----

#[test]
fn ac04b_rquickjs_is_a_workspace_dependency_without_parallel() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("workspace Cargo.toml");
    let section = manifest
        .split("[workspace.dependencies]")
        .nth(1)
        .expect("[workspace.dependencies] section")
        .split("\n[")
        .next()
        .unwrap();
    let line = section
        .lines()
        .find(|l| l.trim_start().starts_with("rquickjs"))
        .expect("rquickjs declared in [workspace.dependencies]");
    assert!(!line.contains("parallel"), "{line}");

    let meta = cargo_metadata(false);
    let dep = package(&meta, "sendrook-script")["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .find(|d| d["name"] == "rquickjs" && d["kind"].is_null())
        .expect("sendrook-script depends on rquickjs");
    assert!(!dep["features"].to_string().contains("parallel"), "{dep}");
    for node in meta["resolve"]["nodes"].as_array().expect("resolve nodes") {
        let id = node["id"].as_str().unwrap_or_default();
        if id.contains("rquickjs") {
            let features = node["features"].to_string();
            assert!(!features.contains("parallel"), "{id}: {features}");
        }
    }
}

// ---- sendrook-soap sits right above the model, used by the engine and test-support ----

/// Direct normal (non-dev, non-build) dependency names of `pkg`.
fn normal_deps<'a>(meta: &'a serde_json::Value, pkg: &str) -> BTreeSet<&'a str> {
    package(meta, pkg)["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .filter(|d| d["kind"].is_null())
        .map(|d| d["name"].as_str().expect("dependency name"))
        .collect()
}

#[test]
fn ac04_c_soap_in_the_layering_matrix_used_by_the_engine_only() {
    let allowed = allowed();
    assert_eq!(allowed["sendrook-soap"], BTreeSet::from(["sendrook-model"]));
    assert!(FORBIDDEN_IN_PURE.contains(&("sendrook-soap", "tokio")));
    assert_eq!(
        allowed["sendrook-http"],
        BTreeSet::from(["sendrook-model", "sendrook-auth"])
    );
    let users: Vec<_> = allowed
        .iter()
        .filter(|(_, deps)| deps.contains("sendrook-soap"))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(users, ["sendrook-engine", "sendrook-test-support"]);

    let meta = cargo_metadata(true);
    assert!(
        normal_deps(&meta, "sendrook-engine").contains("sendrook-soap"),
        "sendrook-engine must depend on sendrook-soap"
    );
    let http: BTreeSet<_> = normal_deps(&meta, "sendrook-http")
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(http, BTreeSet::from(["sendrook-model", "sendrook-auth"]));
    for adapter in ["sendrook-cli", "sendrook-app"] {
        let direct = normal_deps(&meta, adapter);
        for dep in ["sendrook-soap", "rumqttc"] {
            assert!(!direct.contains(dep), "{adapter} depends on {dep}");
        }
    }
}

#[test]
fn ac04_c_soap_reaches_only_the_model_and_no_tokio() {
    let meta = cargo_metadata(false);
    let workspace: Vec<_> = normal_deps(&meta, "sendrook-soap")
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(workspace, ["sendrook-model"]);
    let closure = normal_closure(&meta, "sendrook-soap", &[]);
    let reached: Vec<_> = closure
        .iter()
        .filter(|n| n.starts_with("sendrook-") && *n != "sendrook-model")
        .collect();
    assert!(reached.is_empty(), "sendrook-soap reaches {reached:?}");
    assert!(!closure.contains("tokio"), "sendrook-soap reaches tokio");
}

// ---- AC-02: sendrook-git sits right above the model, used by the engine only ----

#[test]
fn ac02_a_git_in_the_layering_matrix_used_by_the_engine_only() {
    let allowed = allowed();
    assert_eq!(allowed["sendrook-git"], BTreeSet::from(["sendrook-model"]));
    assert!(FORBIDDEN_IN_PURE.contains(&("sendrook-git", "tokio")));
    let users: Vec<_> = allowed
        .iter()
        .filter(|(_, deps)| deps.contains("sendrook-git"))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(users, ["sendrook-engine"]);

    let meta = cargo_metadata(true);
    assert!(
        normal_deps(&meta, "sendrook-engine").contains("sendrook-git"),
        "sendrook-engine must depend on sendrook-git"
    );
    for adapter in ["sendrook-cli", "sendrook-app"] {
        let direct = normal_deps(&meta, adapter);
        for dep in ["sendrook-git", "gix"] {
            assert!(!direct.contains(dep), "{adapter} depends on {dep}");
        }
    }
}

#[test]
fn ac02_b_only_sendrook_git_depends_on_gix() {
    let meta = cargo_metadata(true);
    let users: BTreeSet<&str> = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .filter(|p| {
            p["dependencies"]
                .as_array()
                .expect("dependencies array")
                .iter()
                .any(|d| d["name"] == "gix" && d["kind"].is_null())
        })
        .map(|p| p["name"].as_str().expect("package name"))
        .collect();
    assert_eq!(users, BTreeSet::from(["sendrook-git"]));
}

#[test]
fn ac02_b_git_reaches_only_its_listed_deps_and_no_tokio() {
    let meta = cargo_metadata(false);
    let direct = normal_deps(&meta, "sendrook-git");
    let listed = BTreeSet::from([
        "dunce",
        "gix",
        "libc",
        "sendrook-model",
        "similar",
        "thiserror",
    ]);
    assert!(
        direct.is_subset(&listed),
        "sendrook-git depends on {direct:?}"
    );
    let closure = normal_closure(&meta, "sendrook-git", &[]);
    let reached: Vec<_> = closure
        .iter()
        .filter(|n| n.starts_with("sendrook-") && *n != "sendrook-model")
        .collect();
    assert!(reached.is_empty(), "sendrook-git reaches {reached:?}");
    assert!(!closure.contains("tokio"), "sendrook-git reaches tokio");
}

#[test]
fn ac04_c_soap_on_tokio_or_adapters_on_soap_fail_layering() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    let found = violations(&tampered(packages, "sendrook-soap", "tokio"));
    let expected = "sendrook-soap must stay pure but depends on tokio".to_owned();
    assert!(found.contains(&expected), "got {found:?}");
    for user in ["sendrook-cli", "sendrook-app", "sendrook-http"] {
        let found = violations(&tampered(packages, user, "sendrook-soap"));
        let expected = format!("{user} -> sendrook-soap is not allowed");
        assert!(found.contains(&expected), "{user}: got {found:?}");
    }
}
