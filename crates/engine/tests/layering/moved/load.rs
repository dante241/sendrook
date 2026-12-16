//! Load testing leaves the engine for sendrook-load.

use std::collections::BTreeSet;

use sendrook_engine::Engine;
use sendrook_load::LoadEngine;

use super::super::{allowed, cargo_metadata, normal_deps};
use super::common::{code, read, repo_root, rust_files};

const LOAD: &str = "sendrook-load";

#[test]
fn moved_load_left_the_engine() {
    for rel in [
        "crates/engine/src/load.rs",
        "crates/engine/src/load/metrics.rs",
        "crates/engine/src/load/parse.rs",
        "crates/engine/src/load/spec.rs",
    ] {
        assert!(!repo_root().join(rel).exists(), "{rel} must be removed");
    }
}

#[test]
fn moved_load_m1_engine_src_defines_no_load_methods() {
    // The load methods reach `Engine` only through `impl LoadEngine for Engine`.
    let methods = regex::Regex::new(
        r"\bfn\s+(load_plan|load_test|load_tests|save_load_test|delete_load_test|load_test_blocking)\b",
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
fn moved_load_m2_public_api_and_engine_implements_load_engine() {
    fn _impl<T: LoadEngine>() {}
    _impl::<Engine>();
    // Importing the names is the check; signatures are proven by the existing callers
    // (runner load_* tests, perf_load, app and cli).
    #[allow(unused_imports)]
    use sendrook_load::{
        DEFAULT_VUS, MAX_VUS, Metrics, Sample, evaluate_thresholds, nearest_rank, parse_duration,
        parse_error_rate, spec_config, validate,
    };
}

#[test]
fn moved_load_m4_manifest_edges_and_allowed_matrix() {
    let meta = cargo_metadata(true);
    let load: BTreeSet<&str> = normal_deps(&meta, LOAD)
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        load,
        BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        "normal sendrook-* deps of {LOAD}"
    );
    let allowed = allowed();
    assert_eq!(
        allowed.get(LOAD),
        Some(&BTreeSet::from(["sendrook-engine", "sendrook-model"])),
        "allowed()[{LOAD}]"
    );
    for root in ["sendrook-app", "sendrook-cli"] {
        assert!(
            normal_deps(&meta, root).contains(LOAD),
            "{root} must depend on {LOAD}"
        );
        assert!(
            allowed.get(root).is_some_and(|deps| deps.contains(LOAD)),
            "allowed()[{root}] must contain {LOAD}"
        );
    }
}

#[test]
fn moved_load_m5_architecture_row_is_l5_over_engine_and_model() {
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|').nth(1).is_some_and(|c| {
                let c = c.replace('`', "");
                let c = c.trim();
                c == LOAD || c == "load"
            })
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-load row");
    let cells: Vec<String> = row.split('|').map(|c| c.replace('`', "")).collect();
    assert!(
        cells.get(2).is_some_and(|c| c.contains("L5")),
        "layer of {LOAD}: {row}"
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
        BTreeSet::from(["engine", "model"]),
        "dependencies of {LOAD}: {row}"
    );
}

#[test]
fn moved_load_m6_engine_run_history_used_by_load_is_public() {
    let _ = (Engine::record_load_run, Engine::run_history_list);
}

#[test]
fn moved_load_m7_rust_dep_lists_name_load() {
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
            decl[..end].contains("\"sendrook-load\""),
            "{name} in {rel} must list \"sendrook-load\""
        );
    }
}
