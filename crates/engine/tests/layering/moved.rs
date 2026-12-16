//! Modules leave the engine for their own crates.

use std::collections::BTreeSet;
use std::path::Path;

use super::{allowed, cargo_metadata, package};

fn repo_root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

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

/// The manifest inherits its package metadata from the workspace.
#[test]
fn moved_test_support_manifest_inherits_the_workspace_package_fields() {
    let manifest = read("crates/test-support/Cargo.toml");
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
            "crates/test-support/Cargo.toml must set `{line}`"
        );
    }
}

/// The plugin fixtures `include_str!` the `.wat` files of `crates/plugin/tests/fixtures`
/// by paths that resolve from the module's new home in `crates/test-support/src`.
#[test]
fn moved_test_support_plugin_fixture_paths_resolve_from_the_new_crate() {
    let dir = repo_root().join("crates/test-support/src");
    let source = read("crates/test-support/src/plugins.rs");
    let paths: Vec<&str> = source
        .split("include_str!(\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert!(
        paths.iter().any(|p| p.contains("plugin/tests/fixtures/")),
        "plugins.rs must include the crates/plugin/tests/fixtures .wat files"
    );
    let missing: Vec<&&str> = paths.iter().filter(|p| !dir.join(p).is_file()).collect();
    assert!(
        missing.is_empty(),
        "include_str! paths not found from crates/test-support/src: {missing:?}"
    );
}

/// `ARCHITECTURE.md` lists the crate in the `dev` layer, allowed {model, soap}.
#[test]
fn moved_test_support_is_a_dev_row_of_the_architecture_table() {
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|')
                .nth(1)
                .is_some_and(|c| c.trim().trim_matches('`') == "sendrook-test-support")
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-test-support row");
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    assert_eq!(
        cells.get(2),
        Some(&"dev"),
        "layer of sendrook-test-support: {row}"
    );
    let deps: BTreeSet<&str> = cells
        .get(3)
        .expect("dependency column")
        .split(", ")
        .map(|d| d.trim_matches('`'))
        .collect();
    assert_eq!(
        deps,
        BTreeSet::from(["sendrook-model", "sendrook-soap"]),
        "allowed dependencies of sendrook-test-support: {row}"
    );
}

/// The fixture-only crates leave the engine's normal dependencies; `wat` is a
/// normal dependency of the test-support crate alone.
#[test]
fn moved_test_support_takes_the_fixture_only_dependencies() {
    let meta = cargo_metadata(true);
    for dep in ["rcgen", "wat", "tokio-rustls"] {
        assert!(
            !normal_users(&meta, dep).contains("sendrook-engine"),
            "sendrook-engine still has a normal dependency on {dep}"
        );
    }
    assert_eq!(
        normal_users(&meta, "wat"),
        BTreeSet::from(["sendrook-test-support"]),
        "crates with a normal `wat` dependency"
    );
}

/// The test fixtures live in `sendrook-test-support`: the engine keeps no
/// `fixture` module, no `fixture` feature, and no crate depends on the
/// test-support crate outside its dev-dependencies.
#[test]
fn moved_test_support_engine_has_no_fixture() {
    let src = repo_root().join("crates/engine/src");
    for left in ["fixture", "fixture.rs"] {
        assert!(
            !src.join(left).exists(),
            "crates/engine/src/{left} must move to crates/test-support/src"
        );
    }

    let meta = cargo_metadata(true);
    let features = package(&meta, "sendrook-engine")["features"]
        .as_object()
        .expect("features object");
    assert!(
        !features.contains_key("fixture"),
        "sendrook-engine still declares the `fixture` feature"
    );
    assert!(
        features.contains_key("acceptance"),
        "sendrook-engine keeps the `acceptance` feature that gates the acceptance suites"
    );

    let normal_users: BTreeSet<&str> = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .filter(|p| {
            p["dependencies"]
                .as_array()
                .expect("dependencies array")
                .iter()
                .any(|d| d["name"] == "sendrook-test-support" && d["kind"].is_null())
        })
        .map(|p| p["name"].as_str().expect("package name"))
        .collect();
    assert!(
        normal_users.is_empty(),
        "sendrook-test-support must be a dev-dependency only, normal users: {normal_users:?}"
    );
}

/// `sendrook-test-support` is an unpublished workspace crate that depends on
/// the model and the soap crate (with its `fixture` feature) and nothing else
/// inside the workspace.
#[test]
fn moved_test_support_crate_contract() {
    let meta = cargo_metadata(true);
    let pkg = package(&meta, "sendrook-test-support");
    assert_eq!(
        pkg["publish"],
        serde_json::json!([]),
        "sendrook-test-support must set publish = false"
    );

    let deps = pkg["dependencies"].as_array().expect("dependencies array");
    let internal: BTreeSet<&str> = deps
        .iter()
        .filter(|d| d["kind"].is_null())
        .filter_map(|d| d["name"].as_str())
        .filter(|n| n.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        internal,
        BTreeSet::from(["sendrook-model", "sendrook-soap"]),
        "sendrook-test-support internal normal dependencies"
    );
    let soap = deps
        .iter()
        .find(|d| d["name"] == "sendrook-soap" && d["kind"].is_null())
        .expect("sendrook-soap dependency");
    assert!(
        soap["features"]
            .as_array()
            .expect("features array")
            .iter()
            .any(|f| f == "fixture"),
        "sendrook-test-support needs sendrook-soap with the `fixture` feature"
    );

    assert_eq!(
        allowed().get("sendrook-test-support"),
        Some(&BTreeSet::from(["sendrook-model", "sendrook-soap"])),
        "allowed()[\"sendrook-test-support\"]"
    );

    let manifest =
        std::fs::read_to_string(repo_root().join("Cargo.toml")).expect("workspace Cargo.toml");
    assert!(
        manifest.contains(
            r#"sendrook-test-support = { path = "crates/test-support", version = "0.1.0" }"#
        ),
        "[workspace.dependencies] must declare sendrook-test-support"
    );
}

/// The fixture servers that need hyper's `server` feature and `rumqttc` are
/// dependencies of the test-support crate.
#[test]
fn moved_test_support_owns_the_fixture_server_dependencies() {
    let meta = cargo_metadata(true);
    let deps = package(&meta, "sendrook-test-support")["dependencies"]
        .as_array()
        .expect("dependencies array");
    let normal = |name: &str| {
        deps.iter()
            .find(|d| d["name"] == name && d["kind"].is_null())
    };
    assert!(
        normal("rumqttc").is_some(),
        "sendrook-test-support depends on rumqttc"
    );
    let hyper = normal("hyper").expect("sendrook-test-support depends on hyper");
    assert!(
        hyper["features"]
            .as_array()
            .expect("features array")
            .iter()
            .any(|f| f == "server"),
        "sendrook-test-support enables hyper's `server` feature"
    );
}

/// `src` with `//` line comments removed, so commented-out items never count.
fn code(source: &str) -> String {
    source
        .lines()
        .map(|l| l.find("//").map_or(l, |i| &l[..i]))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every `.rs` file under `dir`, recursively.
fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Some `pub use …;` statement in `source` names `item`.
fn reexports(source: &str, item: &str) -> bool {
    let item = regex::Regex::new(&format!(r"\b{item}\b")).expect("item regex");
    regex::Regex::new(r"\bpub\s+use\s+[^;]*;")
        .expect("pub use regex")
        .find_iter(source)
        .any(|m| item.is_match(m.as_str()))
}

/// The fixture modules keep their names under the new crate root, `plugin_wasm`
/// stays reachable at the root, and `closed_port`/`EchoServer` stay under `ai`.
#[test]
fn moved_test_support_keeps_module_and_item_paths() {
    let src = repo_root().join("crates/test-support/src");
    let lib_path = src.join("lib.rs");
    assert!(
        lib_path.is_file(),
        "crates/test-support/src/lib.rs must exist"
    );
    let lib = code(&std::fs::read_to_string(&lib_path).expect("read lib.rs"));

    for m in [
        "ai",
        "trace",
        "sio",
        "graphql_ws",
        "mqtt",
        "soap",
        "plugins",
    ] {
        assert!(
            src.join(format!("{m}.rs")).is_file() || src.join(m).join("mod.rs").is_file(),
            "sendrook_test_support::{m} needs src/{m}.rs or src/{m}/mod.rs"
        );
        let decl = regex::Regex::new(&format!(r"\bpub\s+mod\s+{m}\s*[;{{]")).expect("mod regex");
        assert!(
            decl.is_match(&lib),
            "crates/test-support/src/lib.rs must declare `pub mod {m}`"
        );
    }

    let root_fn = regex::Regex::new(r"\bpub\s+(?:const\s+)?(?:async\s+)?fn\s+plugin_wasm\b")
        .expect("fn regex");
    assert!(
        reexports(&lib, "plugin_wasm") || root_fn.is_match(&lib),
        "sendrook_test_support::plugin_wasm must be reachable at the crate root"
    );

    let mut ai_files = Vec::new();
    if src.join("ai.rs").is_file() {
        ai_files.push(src.join("ai.rs"));
    }
    rust_files(&src.join("ai"), &mut ai_files);
    let ai: Vec<String> = ai_files
        .iter()
        .map(|p| code(&std::fs::read_to_string(p).expect("read ai module file")))
        .collect();
    let closed_port = regex::Regex::new(r"\bpub\s+(?:const\s+)?(?:async\s+)?fn\s+closed_port\b")
        .expect("fn regex");
    assert!(
        ai.iter()
            .any(|s| closed_port.is_match(s) || reexports(s, "closed_port")),
        "sendrook_test_support::ai::closed_port must be public under the ai module"
    );
    let echo_server =
        regex::Regex::new(r"\bpub\s+(?:struct|enum|type)\s+EchoServer\b").expect("type regex");
    assert!(
        ai.iter()
            .any(|s| echo_server.is_match(s) || reexports(s, "EchoServer")),
        "sendrook_test_support::ai::EchoServer must be public under the ai module"
    );
}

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
