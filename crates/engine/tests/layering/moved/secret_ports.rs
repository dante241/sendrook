//! Secret ports live in sendrook-storage.

use std::collections::BTreeSet;

use regex::Regex;

use super::super::{allowed, cargo_metadata, package};
use super::common::{code, read, repo_root, rust_files};

/// Comment-stripped production sources under `dir` (relative to the repo root),
/// with `#[cfg(test)]` modules left in: callers only look for definitions.
fn sources(dir: &str) -> String {
    let mut files = Vec::new();
    rust_files(&repo_root().join(dir), &mut files);
    files.sort();
    files
        .iter()
        .map(|p| code(&std::fs::read_to_string(p).expect("read source")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("regex")
}

/// `name` is reachable at the crate root: defined in `lib.rs` or named by a
/// `pub use` there (glob re-exports count).
fn exported_at_root(lib: &str, name: &str) -> bool {
    re(&format!(r"pub\s+(trait|struct|enum|fn|type)\s+{name}\b")).is_match(lib)
        || re(&format!(r"pub\s+use\s+[^;]*\b{name}\b[^;]*;")).is_match(lib)
        || re(r"pub\s+use\s+(crate::|self::)?secrets::\*\s*;").is_match(lib)
}

fn normal_users_of(meta: &serde_json::Value, dep: &str) -> BTreeSet<String> {
    meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .filter(|p| {
            p["dependencies"]
                .as_array()
                .is_some_and(|ds| ds.iter().any(|d| d["name"] == dep && d["kind"].is_null()))
        })
        .filter_map(|p| p["name"].as_str().map(str::to_owned))
        .collect()
}

fn any_dep(meta: &serde_json::Value, pkg: &str, dep: &str) -> bool {
    package(meta, pkg)["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .any(|d| d["name"] == dep)
}

/// The secret ports are defined in sendrook-storage with the contract
/// signatures and error codes, and exported from the crate root.
#[test]
fn moved_secret_ports_live_in_storage() {
    let src = sources("crates/storage/src");
    let defs = [
        (
            "trait SecretStore",
            r"pub\s+trait\s+SecretStore\b[^{]*\{[^}]*fn\s+get\s*\(\s*&\s*self\s*,\s*key\s*:\s*&\s*str\s*\)\s*->\s*Result\s*<\s*Option\s*<\s*String\s*>\s*,\s*SecretError\s*>",
        ),
        ("SecretError", r"pub\s+(enum|struct)\s+SecretError\b"),
        ("struct MemoryStore", r"pub\s+struct\s+MemoryStore\b"),
        (
            "struct UnavailableStore",
            r"pub\s+struct\s+UnavailableStore\b",
        ),
        (
            "fn secret_key",
            r"pub\s+fn\s+secret_key\s*\(\s*workspace_id\s*:\s*&\s*([\w:]+::)?Id\s*,\s*scope\s*:\s*&\s*([\w:]+::)?SecretScope\s*,\s*var_key\s*:\s*&\s*str\s*,?\s*\)\s*->\s*String",
        ),
        (
            "trait SecretStores: Send + Sync { fn for_root }",
            r"pub\s+trait\s+SecretStores\s*:\s*Send\s*\+\s*Sync\s*\{[^}]*fn\s+for_root\s*\(\s*&\s*self\s*,\s*root\s*:\s*&\s*([\w:]+::)?Path\s*\)\s*->\s*([\w:]+::)?Arc\s*<\s*dyn\s+SecretStore\s*>",
        ),
        (
            "struct OneStore(pub Arc<dyn SecretStore>)",
            r"pub\s+struct\s+OneStore\s*\(\s*pub\s+([\w:]+::)?Arc\s*<\s*dyn\s+SecretStore\s*>\s*\)",
        ),
        (
            "impl SecretStores for OneStore",
            r"impl\s+SecretStores\s+for\s+OneStore\b",
        ),
    ];
    let missing: Vec<_> = defs
        .iter()
        .filter(|(_, p)| !re(p).is_match(&src))
        .map(|(what, _)| *what)
        .collect();
    assert!(
        missing.is_empty(),
        "crates/storage/src must define {missing:?}"
    );

    for c in [
        "secret.store_unavailable",
        "secret.locked",
        "secret.bad_passphrase",
        "secret.backend",
    ] {
        assert!(
            src.contains(&format!("\"{c}\"")),
            "SecretError in crates/storage/src must keep the code {c}"
        );
    }

    let lib = code(&read("crates/storage/src/lib.rs"));
    let hidden: Vec<_> = [
        "SecretStore",
        "SecretStores",
        "OneStore",
        "SecretError",
        "MemoryStore",
        "UnavailableStore",
        "secret_key",
    ]
    .into_iter()
    .filter(|n| !exported_at_root(&lib, n))
    .collect();
    assert!(
        hidden.is_empty(),
        "sendrook_storage must export at its root: {hidden:?}"
    );
}

/// The engine no longer defines the moved ports; only the keychain and age
/// stores stay there for now.
#[test]
fn moved_secret_ports_are_not_defined_in_the_engine() {
    let src = sources("crates/engine/src");
    let defined: Vec<_> = [
        ("trait SecretStore", r"\btrait\s+SecretStore\b"),
        ("trait SecretStores", r"\btrait\s+SecretStores\b"),
        ("SecretError", r"\b(enum|struct)\s+SecretError\b"),
        ("struct MemoryStore", r"\bstruct\s+MemoryStore\b"),
        ("struct UnavailableStore", r"\bstruct\s+UnavailableStore\b"),
        ("struct OneStore", r"\bstruct\s+OneStore\b"),
        ("fn secret_key", r"\bfn\s+secret_key\s*\("),
    ]
    .into_iter()
    .filter(|(_, p)| re(p).is_match(&src))
    .map(|(what, _)| what)
    .collect();
    assert!(
        defined.is_empty(),
        "crates/engine/src must not define {defined:?} (they live in sendrook-storage)"
    );
}

/// `sendrook_test_support::memory_stores() -> Arc<dyn SecretStores>` exists, and
/// test-support's new storage edge is declared in the manifest, `allowed()`
/// and the ARCHITECTURE.md crate table.
#[test]
fn moved_secret_ports_test_support_builds_memory_stores() {
    let src = sources("crates/test-support/src");
    assert!(
        re(r"pub\s+fn\s+memory_stores\s*\(\s*\)\s*->\s*([\w:]+::)?Arc\s*<\s*dyn\s+([\w:]+::)?SecretStores\s*>")
            .is_match(&src),
        "crates/test-support/src must define pub fn memory_stores() -> Arc<dyn SecretStores>"
    );

    let meta = cargo_metadata(true);
    assert!(
        normal_users_of(&meta, "sendrook-storage").contains("sendrook-test-support"),
        "sendrook-test-support must have a normal dependency on sendrook-storage"
    );
    let manifest = read("crates/test-support/Cargo.toml");
    assert!(
        re(r"(?m)^\s*sendrook-storage\s*(\.\s*workspace\s*=\s*true|=\s*\{[^}]*workspace\s*=\s*true)")
            .is_match(&manifest),
        "crates/test-support/Cargo.toml must take sendrook-storage from the workspace"
    );

    assert!(
        allowed()
            .get("sendrook-test-support")
            .is_some_and(|d| d.contains("sendrook-storage")),
        "allowed()[\"sendrook-test-support\"] must contain sendrook-storage"
    );

    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|').nth(1).map(|c| c.trim().trim_matches('`')) == Some("sendrook-test-support")
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-test-support row");
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    assert_eq!(
        cells.get(2),
        Some(&"dev"),
        "layer of sendrook-test-support: {row}"
    );
    assert!(
        cells.get(3).is_some_and(|c| c.contains("sendrook-storage")),
        "allowed dependencies of sendrook-test-support must list sendrook-storage: {row}"
    );
}

/// Storage still depends on the model only, and the CLI gets the ports through
/// the engine instead of depending on storage.
#[test]
fn moved_secret_ports_cli_adds_no_storage_dep() {
    assert_eq!(
        allowed().get("sendrook-storage"),
        Some(&BTreeSet::from(["sendrook-model"])),
        "allowed()[\"sendrook-storage\"] must stay {{sendrook-model}}"
    );
    let meta = cargo_metadata(true);
    assert!(
        !any_dep(&meta, "sendrook-cli", "sendrook-storage"),
        "sendrook-cli must not depend on sendrook-storage"
    );
}
