//! The committed TypeScript bindings must equal what the Rust command surface generates.
//! Regenerate with `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`.

use std::path::Path;

use specta_typescript::Typescript;
#[test]
fn ac01_d_bindings_report_kind_has_html_and_no_load_types() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let ts = std::fs::read_to_string(path).unwrap();
    assert!(
        ts.contains(r#"export type ReportKind = "junit" | "json" | "html""#),
        "ReportKind lacks html"
    );
    for name in ["LoadReport", "LoadEvent"] {
        assert!(
            !ts.contains(&format!("export type {name} ")),
            "{name} is exported to the UI"
        );
    }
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
