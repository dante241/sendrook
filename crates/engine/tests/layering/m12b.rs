//! The local MCP server crate sits at L5: its edges in `allowed()`, `LAYERS`, the
//! architecture table, the hyper server users and the docs that name it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::arch::{LAYERS, architecture_doc, crate_table};
use super::{allowed, cargo_metadata, normal_closure, normal_deps};

const SERVER: &str = "sendrook-mcp-server";

#[test]
fn ac33_a_mcp_server_edges_layer_and_table_row() {
    let expected = BTreeSet::from([
        "sendrook-engine",
        "sendrook-model",
        "sendrook-mcp",
        "sendrook-http",
        "sendrook-storage",
    ]);
    assert_eq!(allowed()[SERVER], expected);
    assert!(
        LAYERS.contains(&(SERVER, "L5")),
        "LAYERS lacks {SERVER} at L5"
    );

    let table = crate_table(&architecture_doc());
    let (layer, deps) = table
        .get(SERVER)
        .unwrap_or_else(|| panic!("ARCHITECTURE.md has no {SERVER} row"));
    assert_eq!(layer, "L5");
    let expected: BTreeSet<String> = expected.iter().map(|d| (*d).to_owned()).collect();
    assert_eq!(deps, &expected);
}

#[test]
fn ac33_b_mcp_client_unchanged_roots_use_the_server_ai_does_not() {
    let allowed = allowed();
    assert_eq!(
        allowed["sendrook-mcp"],
        BTreeSet::from(["sendrook-model", "sendrook-http"])
    );
    assert!(allowed["sendrook-app"].contains(SERVER));
    assert!(allowed["sendrook-cli"].contains(SERVER));
    assert!(!allowed["sendrook-ai"].contains(SERVER));

    let meta = cargo_metadata(true);
    for root in ["sendrook-app", "sendrook-cli"] {
        assert!(
            normal_deps(&meta, root).contains(SERVER),
            "{root} has no normal dependency on {SERVER}"
        );
    }
    let meta = cargo_metadata(false);
    assert!(
        !normal_closure(&meta, "sendrook-ai", &[]).contains(SERVER),
        "sendrook-ai reaches {SERVER}"
    );
}

#[test]
fn ac33_c_hyper_server_users_are_mock_test_support_and_mcp_server() {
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
                .any(|d| {
                    d["name"] == "hyper"
                        && d["kind"].is_null()
                        && d["features"]
                            .as_array()
                            .expect("features array")
                            .iter()
                            .any(|f| f == "server")
                })
        })
        .map(|p| p["name"].as_str().expect("package name"))
        .collect();
    assert_eq!(
        users,
        BTreeSet::from(["sendrook-mock", "sendrook-test-support", SERVER])
    );
}

#[test]
fn ac33_d_docs_and_rules_name_the_mcp_server_crate() {
    let doc = architecture_doc();
    let ar01 = doc
        .lines()
        .find(|l| l.trim_start().starts_with('|') && l.contains("AR-01"))
        .expect("ARCHITECTURE.md has an AR-01 row");
    assert!(
        !ar01.contains("chỗ dành sẵn, chưa có crate"),
        "AR-01 still calls mcp-server a placeholder"
    );
    assert!(ar01.contains("mcp-server"), "AR-01 lacks mcp-server");

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(".omp/rules/architecture-index.md");
    let index = std::fs::read_to_string(&path).expect("architecture-index.md");
    let row = index
        .lines()
        .find(|l| l.contains("rust-feature-crates"))
        .expect("architecture-index.md has the feature-crate row");
    assert!(
        row.contains("crates/mcp-server/"),
        "feature-crate row lacks crates/mcp-server/: {row}"
    );
}
