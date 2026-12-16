//! The OS keychain and age fallback secret stores leave the engine for
//! sendrook-platform, and the composition roots hand the engine its stores.

use std::path::Path;

use regex::Regex;

use super::super::{allowed, cargo_metadata, package};
use super::common::{code, read, repo_root, rust_files};

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("regex")
}

/// Whether `pkg` has a normal (not dev, not build) dependency on `dep`.
fn has_normal_dep(meta: &serde_json::Value, pkg: &str, dep: &str) -> bool {
    package(meta, pkg)["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .any(|d| d["name"] == dep && d["kind"].is_null())
}

/// `source` without the bodies of items marked `#[cfg(test)]`.
fn without_test_items(source: &str) -> String {
    let mut out = String::new();
    let mut rest = source;
    while let Some(at) = rest.find("#[cfg(test)]") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "#[cfg(test)]".len()..];
        let semi = after.find(';');
        let brace = after.find('{');
        rest = match (semi, brace) {
            (Some(s), Some(b)) if s < b => &after[s + 1..],
            (Some(s), None) => &after[s + 1..],
            (_, Some(b)) => {
                let mut depth = 0usize;
                let mut end = after.len();
                for (i, c) in after[b..].char_indices() {
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = b + i + 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                &after[end..]
            }
            (None, None) => "",
        };
    }
    out.push_str(rest);
    out
}

fn is_test_file(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == "tests")
        || path
            .file_stem()
            .is_some_and(|s| s == "tests" || s == "test")
}

/// Comment-stripped, non-test sources of `crates/engine/src`.
fn engine_sources() -> String {
    let mut files = Vec::new();
    rust_files(&repo_root().join("crates/engine/src"), &mut files);
    files.sort();
    files
        .iter()
        .filter(|p| !is_test_file(p.strip_prefix(repo_root()).unwrap_or(p)))
        .map(|p| without_test_items(&code(&std::fs::read_to_string(p).expect("read source"))))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The engine has no normal dependency on age, keyring-core or an OS keyring
/// store; platform has a normal dependency on age and sendrook-storage.
#[test]
fn moved_keychain_store_dependencies_move_to_platform() {
    let meta = cargo_metadata(true);
    let engine: Vec<_> = [
        "age",
        "keyring-core",
        "apple-native-keyring-store",
        "windows-native-keyring-store",
        "zbus-secret-service-keyring-store",
    ]
    .into_iter()
    .filter(|d| has_normal_dep(&meta, "sendrook-engine", d))
    .collect();
    assert!(
        engine.is_empty(),
        "sendrook-engine must not have a normal dependency on {engine:?}"
    );
    let platform: Vec<_> = ["age", "sendrook-storage"]
        .into_iter()
        .filter(|d| !has_normal_dep(&meta, "sendrook-platform", d))
        .collect();
    assert!(
        platform.is_empty(),
        "sendrook-platform must have a normal dependency on {platform:?}"
    );
}

/// The engine's non-test sources define none of the store types and no
/// `default_store`.
#[test]
fn moved_keychain_engine_defines_no_store() {
    let src = engine_sources();
    let found: Vec<_> = [
        r"\b(struct|enum|type)\s+AgeFileStore\b",
        r"\b(struct|enum|type)\s+FallbackStore\b",
        r"\b(struct|enum|type)\s+KeyringStore\b",
        r"\bfn\s+default_store\b",
    ]
    .into_iter()
    .filter(|p| re(p).is_match(&src))
    .collect();
    assert!(
        found.is_empty(),
        "crates/engine/src (non-test) must not match {found:?}"
    );
}

/// `SharedOptions` has no `Default`; it is built with `SharedOptions::new` from
/// the secret stores.
#[test]
fn moved_keychain_shared_options_have_no_default() {
    let src = engine_sources();
    assert!(
        !re(r"impl\s*(<[^>]*>)?\s*([\w:]+::)?Default\s+for\s+SharedOptions\b").is_match(&src),
        "SharedOptions must not impl Default"
    );
    assert!(
        !re(r"#\s*\[\s*derive\s*\([^)]*\bDefault\b[^)]*\)\s*\]\s*(#\s*\[[^\]]*\]\s*)*(pub(\([^)]*\))?\s+)?struct\s+SharedOptions\b")
            .is_match(&src),
        "SharedOptions must not derive Default"
    );
    let has_new = re(r"impl\s+SharedOptions\s*\{").find_iter(&src).any(|m| {
        let body = &src[m.end()..];
        let mut depth = 1usize;
        let end = body
            .char_indices()
            .find(|&(_, c)| {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                depth == 0
            })
            .map_or(body.len(), |(i, _)| i);
        re(r"\bfn\s+new\s*\([^)]*\bSecretStores\b[^)]*\)").is_match(&body[..end])
    });
    assert!(
        has_new,
        "impl SharedOptions must have a `fn new` taking the secret stores (Arc<dyn SecretStores>)"
    );
}

/// cli and app depend on platform; `allowed()` and the ARCHITECTURE.md row of
/// platform (layer L6a) carry platform → storage.
#[test]
fn moved_keychain_composition_roots_and_platform_edges() {
    let meta = cargo_metadata(true);
    for pkg in ["sendrook-cli", "sendrook-app"] {
        assert!(
            has_normal_dep(&meta, pkg, "sendrook-platform"),
            "{pkg} must have a normal dependency on sendrook-platform"
        );
    }

    assert!(
        allowed()
            .get("sendrook-platform")
            .is_some_and(|d| d.contains("sendrook-storage")),
        "allowed()[\"sendrook-platform\"] must contain sendrook-storage"
    );

    let doc = read("ARCHITECTURE.md");
    let cells = |line: &str| -> Vec<String> {
        line.split('|')
            .map(|c| c.trim().trim_matches('`').trim().to_owned())
            .collect()
    };
    let row = doc
        .lines()
        .filter(|l| l.trim_start().starts_with('|'))
        .map(cells)
        .find(|c| c.iter().any(|x| x == "sendrook-platform") && c.iter().any(|x| x == "L6a"))
        .expect("ARCHITECTURE.md crate table has a sendrook-platform row in layer L6a");
    let storage = re(r"(^|[^\w-])sendrook-storage([^\w-]|$)");
    assert!(
        row.iter()
            .filter(|c| c.as_str() != "sendrook-platform")
            .any(|c| storage.is_match(c)),
        "ARCHITECTURE.md row of sendrook-platform must list sendrook-storage: {row:?}"
    );
}
