//! M11B: `sendrook-plugin` sits right above the model, used by the engine only,
//! the only crate with `wasmtime` / `wasmparser`, and never reaches tokio or WASI
//! (AC-03).
// AC-38.b and AC-38.c are phase-level checks run by the GATE steps in TZ, not by these tests.

use std::collections::BTreeSet;
use std::process::Command;

use super::{
    FORBIDDEN_IN_PURE, ac22b_cargo_deny_licenses_and_bans_pass, allowed, cargo_metadata,
    normal_deps, package, tampered, violations,
};

/// Workspace crates with a direct normal (non-dev, non-build) dependency on `dep`.
fn normal_users<'a>(meta: &'a serde_json::Value, dep: &str) -> BTreeSet<&'a str> {
    meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .filter(|p| {
            p["dependencies"]
                .as_array()
                .expect("dependencies array")
                .iter()
                .any(|d| d["name"] == dep && d["kind"].is_null())
        })
        .map(|p| p["name"].as_str().expect("package name"))
        .collect()
}

/// The `[workspace.dependencies]` line declaring `name`.
fn workspace_dependency(name: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("workspace Cargo.toml");
    let section = manifest
        .split("[workspace.dependencies]")
        .nth(1)
        .expect("[workspace.dependencies] section")
        .split("\n[")
        .next()
        .unwrap();
    section
        .lines()
        .find(|l| l.split_once('=').is_some_and(|(key, _)| key.trim() == name))
        .unwrap_or_else(|| panic!("{name} not declared in [workspace.dependencies]"))
        .to_owned()
}

/// The direct normal dependency `dep` of workspace crate `pkg`.
fn dependency<'a>(meta: &'a serde_json::Value, pkg: &str, dep: &str) -> &'a serde_json::Value {
    package(meta, pkg)["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .find(|d| d["name"] == dep && d["kind"].is_null())
        .unwrap_or_else(|| panic!("{pkg} has no normal dependency on {dep}"))
}

// ---- AC-03.a: the layering matrix ----

#[test]
fn ac03_a_plugin_in_the_layering_matrix_used_by_the_engine_only() {
    let allowed = allowed();
    assert_eq!(
        allowed["sendrook-plugin"],
        BTreeSet::from(["sendrook-model"])
    );
    assert!(allowed["sendrook-engine"].contains("sendrook-plugin"));
    let users: Vec<_> = allowed
        .iter()
        .filter(|(_, deps)| deps.contains("sendrook-plugin"))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(users, ["sendrook-engine"]);

    let meta = cargo_metadata(true);
    let workspace: BTreeSet<_> = normal_deps(&meta, "sendrook-plugin")
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(workspace, BTreeSet::from(["sendrook-model"]));
    assert_eq!(
        normal_users(&meta, "sendrook-plugin"),
        BTreeSet::from(["sendrook-engine"])
    );
}

#[test]
fn ac03_a_cli_or_app_depending_on_plugin_fails_layering() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    for user in [
        "sendrook-cli",
        "sendrook-app",
        "sendrook-workspace",
        "sendrook-http",
    ] {
        let found = violations(&tampered(packages, user, "sendrook-plugin"));
        let expected = format!("{user} -> sendrook-plugin is not allowed");
        assert!(
            found.contains(&expected),
            "{user}: expected `{expected}`, got {found:?}"
        );
    }
    let found = violations(&tampered(packages, "sendrook-plugin", "sendrook-http"));
    let expected = "sendrook-plugin -> sendrook-http is not allowed".to_owned();
    assert!(found.contains(&expected), "got {found:?}");
}

// ---- AC-03.b: wasmtime / wasmparser only in the plugin crate; wat optional in the engine ----

#[test]
fn ac03_b_only_sendrook_plugin_depends_on_wasmtime_and_wasmparser() {
    let meta = cargo_metadata(true);
    for dep in ["wasmtime", "wasmparser"] {
        assert_eq!(
            normal_users(&meta, dep),
            BTreeSet::from(["sendrook-plugin"]),
            "{dep}"
        );
    }
}

#[test]
fn ac03_b_engine_has_wat_only_as_an_optional_fixture_dependency() {
    let meta = cargo_metadata(true);
    assert_eq!(
        normal_users(&meta, "wat"),
        BTreeSet::from(["sendrook-engine"])
    );
    let wat = dependency(&meta, "sendrook-engine", "wat");
    assert_eq!(wat["optional"], true, "{wat}");
    let fixture: Vec<&str> = package(&meta, "sendrook-engine")["features"]["fixture"]
        .as_array()
        .expect("engine feature `fixture`")
        .iter()
        .filter_map(|f| f.as_str())
        .collect();
    assert!(
        fixture.iter().any(|f| *f == "dep:wat" || *f == "wat"),
        "feature fixture: {fixture:?}"
    );
    let features = package(&meta, "sendrook-engine")["features"]
        .as_object()
        .expect("engine features");
    for (name, list) in features
        .iter()
        .filter(|(name, _)| name.as_str() != "fixture")
    {
        let turns_on_wat = list
            .as_array()
            .expect("feature list")
            .iter()
            .any(|f| f == "dep:wat" || f == "wat");
        assert!(!turns_on_wat, "engine feature {name} enables wat directly");
    }
}

// ---- AC-03.c: the plugin crate stays pure ----

#[test]
fn ac03_c_plugin_reaches_no_tokio_or_wasi() {
    assert!(FORBIDDEN_IN_PURE.contains(&("sendrook-plugin", "tokio")));
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "sendrook-plugin",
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
        "cargo tree -p sendrook-plugin failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tree = String::from_utf8_lossy(&output.stdout);
    let names: BTreeSet<&str> = tree
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    for wanted in ["sendrook-model", "wasmtime", "wasmparser"] {
        assert!(
            names.contains(wanted),
            "{wanted} missing from tree:\n{tree}"
        );
    }
    let bad: Vec<_> = ["tokio", "wasmtime-wasi", "wasi-common"]
        .into_iter()
        .filter(|f| names.contains(f))
        .collect();
    assert!(bad.is_empty(), "sendrook-plugin reaches {bad:?}");
}

#[test]
fn ac03_c_plugin_depending_on_tokio_fails_layering() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    let found = violations(&tampered(packages, "sendrook-plugin", "tokio"));
    let expected = "sendrook-plugin must stay pure but depends on tokio".to_owned();
    assert!(found.contains(&expected), "got {found:?}");
}

// ---- AC-03.d: workspace dependency declarations, plugin deps, cargo deny ----

#[test]
fn ac03_d_workspace_declares_wasmtime_wasmparser_wat_and_the_plugin_crate() {
    let wasmtime = workspace_dependency("wasmtime");
    for part in [
        "version = \"51.0.1\"",
        "default-features = false",
        "features = [\"runtime\", \"cranelift\", \"std\"]",
    ] {
        assert!(wasmtime.contains(part), "{wasmtime} lacks {part}");
    }
    let wasmparser = workspace_dependency("wasmparser");
    assert!(wasmparser.contains("\"0.263\""), "{wasmparser}");
    let wat = workspace_dependency("wat");
    // `~1.263`, not caret: wat 1.264 pulls a second wasmparser 0.264; the tilde keeps
    // one wasmparser 0.263 shared with wasmtime 51.
    assert!(wat.contains("\"~1.263\""), "{wat}");
    let plugin = workspace_dependency("sendrook-plugin");
    for part in ["path = \"crates/plugin\"", "version = \"0.1.0\""] {
        assert!(plugin.contains(part), "{plugin} lacks {part}");
    }

    let meta = cargo_metadata(true);
    let resolved = dependency(&meta, "sendrook-plugin", "wasmtime");
    assert_eq!(resolved["uses_default_features"], false, "{resolved}");
    let features: BTreeSet<&str> = resolved["features"]
        .as_array()
        .expect("features array")
        .iter()
        .filter_map(|f| f.as_str())
        .collect();
    assert_eq!(
        features,
        BTreeSet::from(["runtime", "cranelift", "std"]),
        "{resolved}"
    );
}

#[test]
fn ac03_d_plugin_depends_on_its_listed_crates_including_url() {
    let meta = cargo_metadata(true);
    let direct = normal_deps(&meta, "sendrook-plugin");
    let listed = BTreeSet::from([
        "sendrook-model",
        "wasmtime",
        "wasmparser",
        "serde",
        "serde_json",
        "thiserror",
        "url",
    ]);
    assert!(
        direct.is_subset(&listed),
        "sendrook-plugin also depends on {:?}",
        direct.difference(&listed).collect::<Vec<_>>()
    );
    for wanted in ["sendrook-model", "wasmtime", "wasmparser", "url"] {
        assert!(direct.contains(wanted), "direct: {direct:?}");
    }
}

#[test]
fn ac03_d_cargo_deny_passes_with_wasmtime_resolved() {
    let meta = cargo_metadata(false);
    let wasmtime: Vec<&str> = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .filter(|p| p["name"] == "wasmtime")
        .filter_map(|p| p["version"].as_str())
        .collect();
    assert_eq!(wasmtime, ["51.0.1"], "resolved wasmtime versions");
    ac22b_cargo_deny_licenses_and_bans_pass();
}
