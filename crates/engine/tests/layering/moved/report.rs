//! Reports leave the engine for sendrook-report.

use std::collections::BTreeSet;

use super::super::{allowed, cargo_metadata, normal_deps};
use super::common::{code, read, repo_root, rust_files};

const REPORT: &str = "sendrook-report";

#[test]
fn moved_report_m1_engine_report_sources_are_gone() {
    for rel in [
        "crates/engine/src/report.rs",
        "crates/engine/src/report/html.rs",
    ] {
        assert!(!repo_root().join(rel).exists(), "{rel} must be removed");
    }
}

#[test]
fn moved_report_m2_formatters_are_public_in_sendrook_report() {
    // Importing the names is the check; signatures and byte output are proven by the
    // existing callers and report tests.
    #[allow(unused_imports)]
    use sendrook_report::mock::{
        mock_diagnostic_error_json, mock_error_json, mock_hit_json, mock_listening_json,
        mock_reload_json, mock_stopped_json,
    };
    #[allow(unused_imports)]
    use sendrook_report::{
        call_error_json, default_load_report_path, default_report_path, grpc_json, grpc_text,
        load_html, load_json, mcp_json, mcp_text, run_error_json, run_html, run_json, run_junit,
        send_error_json, set_send_error, write_load_report, write_run_report,
    };
    let _ = std::any::type_name::<sendrook_model::ReportKind>();
}

#[test]
fn moved_report_m3_report_does_not_reexport_report_kind() {
    let mut files = Vec::new();
    rust_files(&repo_root().join("crates/report/src"), &mut files);
    assert!(!files.is_empty(), "crates/report/src has Rust sources");
    let reexport = regex::Regex::new(r"pub(\([^)]*\))?\s+use\b[^;]*\bReportKind\b").unwrap();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        assert!(
            !reexport.is_match(&code(&source)),
            "{} must not re-export ReportKind (callers use sendrook_model::ReportKind)",
            file.display()
        );
    }
}

#[test]
fn moved_report_m4_manifest_edges_and_allowed_matrix() {
    let meta = cargo_metadata(true);
    let report: BTreeSet<&str> = normal_deps(&meta, REPORT)
        .into_iter()
        .filter(|d| d.starts_with("sendrook-"))
        .collect();
    assert_eq!(
        report,
        BTreeSet::from(["sendrook-engine", "sendrook-model"]),
        "normal sendrook-* deps of {REPORT}"
    );
    assert!(
        normal_deps(&meta, "sendrook-cli").contains(REPORT),
        "sendrook-cli must depend on {REPORT}"
    );
    let allowed = allowed();
    assert_eq!(
        allowed.get(REPORT),
        Some(&BTreeSet::from(["sendrook-engine", "sendrook-model"])),
        "allowed()[{REPORT}]"
    );
    assert!(
        allowed
            .get("sendrook-cli")
            .is_some_and(|deps| deps.contains(REPORT)),
        "allowed()[sendrook-cli] must contain {REPORT}"
    );
}

#[test]
fn moved_report_m5_architecture_row_is_l5_over_engine_and_model() {
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|').nth(1).is_some_and(|c| {
                let c = c.replace('`', "");
                let c = c.trim();
                c == REPORT || c == "report"
            })
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-report row");
    let cells: Vec<String> = row.split('|').map(|c| c.replace('`', "")).collect();
    assert!(
        cells.get(2).is_some_and(|c| c.contains("L5")),
        "layer of {REPORT}: {row}"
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
        "dependencies of {REPORT}: {row}"
    );
}

#[test]
fn moved_report_m6_rules_cover_crates_report() {
    let index = read(".omp/rules/architecture-index.md");
    assert!(
        index
            .lines()
            .any(|l| l.contains("`crates/report/**`") && l.contains("`rust-feature-crates`")),
        "architecture-index maps crates/report/** to rust-feature-crates"
    );
    let rule = read(".omp/rules/rust-feature-crates.md");
    let scope = rule
        .lines()
        .find(|l| l.starts_with("scope:"))
        .expect("rust-feature-crates has a scope line");
    assert!(
        scope.contains("(crates/report/"),
        "rust-feature-crates scope covers crates/report/**: {scope}"
    );
}

#[test]
fn moved_report_m8_rust_dep_lists_name_report() {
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
            decl[..end].contains("\"sendrook-report\""),
            "{name} in {rel} must list \"sendrook-report\""
        );
    }
}
