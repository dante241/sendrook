//! Mock servers leave the engine for sendrook-mock.

use std::collections::BTreeSet;
use std::sync::Arc;

use sendrook_engine::{Engine, EngineError, OwnWrites};
use sendrook_mock::Mocks;
use sendrook_model::{Id, MockDef, MockHit, MockInfo, MockKnobs, SavedMock};

use super::super::{allowed, cargo_metadata, normal_deps};
use super::common::{code, read, repo_root, rust_files};

const MOCK: &str = "sendrook-mock";

#[test]
fn moved_mock_left_the_engine() {
    for rel in [
        "crates/engine/src/mock.rs",
        "crates/engine/src/mock/examples.rs",
        "crates/engine/src/mock/live.rs",
        "crates/engine/src/mock/reload.rs",
        "crates/engine/src/mock/saved.rs",
        "crates/engine/src/mock/serve.rs",
        "crates/engine/src/mock/source.rs",
        "crates/engine/src/saved.rs",
    ] {
        assert!(!repo_root().join(rel).exists(), "{rel} must be removed");
    }
}

#[test]
fn moved_mock_m1_engine_src_defines_no_mock_methods() {
    let methods = regex::Regex::new(
        r"\bfn\s+(mock_start|mock_start_saved|mock_start_blocking|mock_stop|mock_stop_all|mock_list|mock_traffic|mock_update|mock_servers|mock_server_create|mock_server_delete)\b",
    )
    .unwrap();
    let mut files = Vec::new();
    rust_files(&repo_root().join("crates/engine/src"), &mut files);
    assert!(!files.is_empty(), "crates/engine/src has Rust sources");
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        if let Some(m) = methods.find(&code(&source)) {
            panic!("{} still defines `{}`", file.display(), m.as_str());
        }
    }
}

#[test]
fn moved_mock_m2_mocks_api_takes_the_engine_first() {
    fn _impl<T: OwnWrites>() {}
    _impl::<Mocks>();
    let _: fn() -> Arc<Mocks> = Mocks::new;

    // Compile-level: each method takes `&Engine` first, the rest as before the move.
    async fn signatures(
        mocks: &Arc<Mocks>,
        engine: &Engine,
        defs: (MockDef, MockDef),
        id: Id,
        knobs: MockKnobs,
        spec_path: &str,
    ) {
        let _: Result<MockInfo, EngineError> = mocks.mock_start(engine, defs.0).await;
        let _: Result<MockInfo, EngineError> = mocks.mock_start_blocking(engine, defs.1);
        let _: Result<MockInfo, EngineError> = mocks.mock_start_saved(engine, id).await;
        let _: Result<bool, EngineError> = mocks.mock_stop(engine, id).await;
        mocks.mock_stop_all(engine);
        let _: Vec<MockInfo> = mocks.mock_list(engine);
        let _: Result<Vec<MockHit>, EngineError> = mocks.mock_traffic(engine, id);
        let _: Result<MockInfo, EngineError> = mocks.mock_update(engine, id, knobs).await;
        let _: Vec<SavedMock> = mocks.mock_servers(engine);
        let _: Result<SavedMock, EngineError> = mocks.mock_server_create(engine, spec_path).await;
        let _: Result<(), EngineError> = mocks.mock_server_delete(engine, id).await;
    }
    let _ = signatures;
}

#[test]
fn moved_mock_m3_mock_report_formatters_live_in_sendrook_mock() {
    // Importing the names is the check; byte output is proven by the existing mock tests.
    #[allow(unused_imports)]
    use sendrook_mock::report::{
        mock_diagnostic_error_json, mock_error_json, mock_hit_json, mock_listening_json,
        mock_reload_json, mock_stopped_json,
    };
    let formatters = regex::Regex::new(
        r"\bfn\s+(mock_listening_json|mock_hit_json|mock_reload_json|mock_stopped_json|mock_error_json|mock_diagnostic_error_json)\b",
    )
    .unwrap();
    let mut files = Vec::new();
    rust_files(&repo_root().join("crates/report/src"), &mut files);
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        if let Some(m) = formatters.find(&code(&source)) {
            panic!("{} still defines `{}`", file.display(), m.as_str());
        }
    }
}

#[test]
fn moved_mock_m4_manifest_edges_and_allowed_matrix() {
    let meta = cargo_metadata(true);
    let mock: BTreeSet<&str> = normal_deps(&meta, MOCK)
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        mock,
        BTreeSet::from([
            "sendrook-engine",
            "sendrook-model",
            "sendrook-spec",
            "sendrook-workspace"
        ]),
        "normal sendrook-* deps of {MOCK}"
    );
    let allowed = allowed();
    assert_eq!(
        allowed.get(MOCK),
        Some(&BTreeSet::from([
            "sendrook-engine",
            "sendrook-model",
            "sendrook-spec",
            "sendrook-workspace"
        ])),
        "allowed()[{MOCK}]"
    );
    for root in ["sendrook-app", "sendrook-cli"] {
        assert!(
            normal_deps(&meta, root).contains(MOCK),
            "{root} must depend on {MOCK} (it builds Mocks::new())"
        );
        assert!(
            allowed.get(root).is_some_and(|deps| deps.contains(MOCK)),
            "allowed()[{root}] must contain {MOCK}"
        );
    }
}

#[test]
fn moved_mock_m5_only_the_mock_has_a_normal_hyper_server_dependency() {
    let meta = cargo_metadata(true);
    let mut users = BTreeSet::new();
    for p in meta["packages"].as_array().expect("packages array") {
        let deps = p["dependencies"].as_array().expect("dependencies array");
        let server = deps.iter().any(|d| {
            d["name"] == "hyper"
                && d["kind"].is_null()
                && d["features"]
                    .as_array()
                    .is_some_and(|f| f.iter().any(|f| f == "server"))
        });
        if server {
            users.insert(p["name"].as_str().expect("package name"));
        }
    }
    assert_eq!(
        users,
        BTreeSet::from([MOCK, "sendrook-test-support", "sendrook-mcp-server"])
    );

    let layering = read("crates/engine/tests/layering.rs");
    assert!(
        layering.contains("fn only_the_mock_has_a_normal_hyper_dependency_with_server"),
        "layering.rs pins the hyper server users as only_the_mock_has_a_normal_hyper_dependency_with_server"
    );
    assert!(
        !layering.contains("only_the_engine_has_a_normal_hyper_dependency_with_server"),
        "layering.rs no longer has only_the_engine_has_a_normal_hyper_dependency_with_server"
    );
}

#[test]
fn moved_mock_m6_architecture_row_is_l5_over_engine_and_model() {
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|').nth(1).is_some_and(|c| {
                let c = c.replace('`', "");
                let c = c.trim();
                c == MOCK || c == "mock"
            })
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-mock row");
    let cells: Vec<String> = row.split('|').map(|c| c.replace('`', "")).collect();
    assert!(
        cells.get(2).is_some_and(|c| c.contains("L5")),
        "layer of {MOCK}: {row}"
    );
    let deps: BTreeSet<&str> = cells
        .get(3)
        .map(|c| {
            c.split([',', ' '])
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(|d| d.strip_prefix("sendrook-").unwrap_or(d))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(
        deps,
        BTreeSet::from(["engine", "model", "spec", "workspace"]),
        "dependencies of {MOCK}: {row}"
    );
}

#[test]
fn moved_mock_m7_rust_dep_lists_name_mock() {
    for (rel, name) in [
        ("crates/model/tests/m2_model.rs", "M12R_RUST_DEPS"),
        (
            "app/src-tauri/tests/acceptance_m2/contract.rs",
            "LATER_RUST_DEPS",
        ),
    ] {
        let source = read(rel);
        let start = source
            .find(&format!("const {name}"))
            .unwrap_or_else(|| panic!("{rel} declares const {name}"));
        let decl = &source[start..];
        let end = decl
            .find("];")
            .or_else(|| decl.find(']'))
            .unwrap_or(decl.len());
        assert!(
            decl[..end].contains("\"sendrook-mock\""),
            "{name} in {rel} must list \"sendrook-mock\""
        );
    }
}
