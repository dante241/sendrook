//! The committed TypeScript bindings must equal what the Rust command surface generates.
//! Regenerate with `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`.

use std::path::Path;

use specta_typescript::Typescript;

/// Model types the M6B GUI reads: AC-01.b types plus the load report types.
const M6B_TYPES: &[&str] = &[
    "Monitor",
    "SavedLoadTest",
    "LoadSpec",
    "MonitorStatus",
    "RunRecordSummary",
    "RunRecord",
    "RunQuery",
    "LoadTestOpen",
    "MonitorFailed",
    "MonitorRan",
    "LoadProgress",
    "ReportFile",
    "Schedule",
    "RunKind",
    "RunSource",
    "RunRecordOutcome",
    "LoadTestSection",
    "LoadReport",
    "LoadEvent",
    "ChartAxis",
    "LoadPlan",
];

#[test]
fn ac01_d_bindings_report_kind_has_html_and_every_m6b_type() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let ts = std::fs::read_to_string(path).unwrap();
    assert!(
        ts.contains(r#"export type ReportKind = "junit" | "json" | "html""#),
        "ReportKind lacks html"
    );
    let missing: Vec<&str> = M6B_TYPES
        .iter()
        .copied()
        .filter(|name| {
            ["", "_Serialize", "_Deserialize"]
                .iter()
                .all(|s| !ts.contains(&format!("export type {name}{s} ")))
        })
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks {missing:?}");
}

#[test]
fn generated_bindings_equal_committed_file() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let builder = sendrook_app::specta_builder::<tauri::Wry>();
    if std::env::var_os("UPDATE_BINDINGS").is_some() {
        builder.export(Typescript::default(), &committed).unwrap();
    }
    let dir = tempfile::tempdir().unwrap();
    let generated = dir.path().join("bindings.ts");
    builder.export(Typescript::default(), &generated).unwrap();
    assert_eq!(
        std::fs::read_to_string(&generated).unwrap(),
        std::fs::read_to_string(&committed).unwrap(),
        "bindings.ts is stale: run UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings"
    );
}
