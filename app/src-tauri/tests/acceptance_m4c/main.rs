#![cfg(feature = "acceptance")]
//! Interop acceptance suite for the desktop adapter (AC-12): the batch import commands
//! are registered, bound, permitted and thin, `import_preview_file` is gone, the bindings
//! carry the batch types and new formats, no `fs:`/`shell:` permission is granted, and the
//! commands work black-box through `sendrook_app::build_app` on `MockRuntime` (real engine)
//! with the shared `drop/` fixture.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance_m4c`.

#[path = "../../../../crates/import/tests/acceptance_m4c/drop.rs"]
mod drop;
mod support;

/// The app's real context (capabilities included). `generate_context!` emits a
/// `#[no_mangle]` symbol, so it expands once per test binary, here; every module calls
/// `crate::context()`.
pub fn context() -> tauri::Context<tauri::test::MockRuntime> {
    tauri::generate_context!()
}

use std::fs;

use serde_json::json;

use support::*;

const COMMANDS: [&str; 3] = [
    "import_preview_paths",
    "import_preview_text",
    "import_commit",
];
const GONE: &str = "import_preview_file";

#[test]
fn ac12_a_batch_commands_registered_bound_permitted_thin_old_one_gone() {
    let bindings = read("../ui/src/lib/bindings.ts");
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    let perms = permissions();
    let found = commands_in_source();
    for cmd in COMMANDS {
        let quoted = format!("\"{cmd}\"");
        assert!(bindings.contains(&quoted), "bindings.ts lacks {cmd}");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
        assert!(
            perms.contains(&allow(cmd)),
            "capability lacks {}",
            allow(cmd)
        );
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
    let quoted = format!("\"{GONE}\"");
    assert!(!build.contains(&quoted), "build.rs still has {GONE}");
    assert!(
        !contract.contains(&quoted),
        "tests/contract.rs still has {GONE}"
    );
    assert!(!bindings.contains(&quoted), "bindings.ts still has {GONE}");
    assert!(
        !perms.contains(&allow(GONE)),
        "capability still allows {GONE}"
    );
    assert!(
        !found.iter().any(|(n, _)| n == GONE),
        "#[tauri::command] {GONE} still defined"
    );
}

#[test]
fn ac12_b_preview_paths_then_commit_through_ipc() {
    let tmp = tempfile::tempdir().unwrap();
    let drop = drop::write_drop(tmp.path());
    let h = harness();
    let _ws = create_workspace(&h.main, "Interop");
    let batch = ok(
        &h.main,
        "import_preview_paths",
        json!({ "paths": [drop.to_str().unwrap()] }),
    );
    let names: Vec<&str> = batch["sources"]
        .as_array()
        .expect("ImportBatch.sources")
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["auth", "checkout.har", "swagger.json"], "{batch}");
    let report = ok(
        &h.main,
        "import_commit",
        json!({
            "id": batch["id"],
            "parent": "Workspace",
            "include": keys(&batch),
            "expectedVarsRevision": revision(&h.main),
        }),
    );
    let created = report["created"].as_array().expect("ImportReport.created");
    assert_eq!(created.len(), 3, "{report}");
}

#[test]
fn ac12_c_empty_include_is_a_coded_ipc_error() {
    let tmp = tempfile::tempdir().unwrap();
    let drop = drop::write_drop(tmp.path());
    let h = harness();
    let _ws = create_workspace(&h.main, "Interop");
    let batch = ok(
        &h.main,
        "import_preview_paths",
        json!({ "paths": [drop.join("swagger.json").to_str().unwrap()] }),
    );
    let e = err(
        &h.main,
        "import_commit",
        json!({
            "id": batch["id"],
            "parent": "Workspace",
            "include": [],
            "expectedVarsRevision": revision(&h.main),
        }),
    );
    assert_eq!(e["code"], "import.nothing_selected", "{e}");
    assert!(e["message"].is_string(), "{e}");
}

/// The right-hand side of `export type <name> = …;` in the bindings.
fn type_alias(bindings: &str, name: &str) -> String {
    let head = format!("export type {name} =");
    let at = bindings
        .find(&head)
        .unwrap_or_else(|| panic!("bindings.ts lacks {head}"));
    let rest = &bindings[at + head.len()..];
    rest[..rest.find(';').unwrap_or(rest.len())]
        .trim()
        .to_string()
}

#[test]
fn ac12_d_bindings_carry_batch_types_and_new_formats() {
    let bindings = read("../ui/src/lib/bindings.ts");
    for name in [
        "ImportBatch",
        "ImportSource",
        "ImportItem",
        "ImportItemKind",
    ] {
        type_alias(&bindings, name);
    }
    let import = type_alias(&bindings, "ImportFormat");
    for id in ["\"bruno\"", "\"har\"", "\"swagger2\"", "\"open_api3\""] {
        assert!(import.contains(id), "ImportFormat lacks {id}: {import}");
    }
    assert_eq!(
        type_alias(&bindings, "ExportFormat"),
        r#""postman" | "har" | "openapi3""#
    );
    assert!(
        !bindings.contains("ImportPreview"),
        "bindings.ts still has ImportPreview"
    );
}

#[test]
fn ac12_e_no_fs_or_shell_permission() {
    for p in permissions() {
        assert!(
            !p.starts_with("fs:") && !p.starts_with("shell:"),
            "capability grants {p}"
        );
    }
}

#[test]
fn ac12_f_collection_export_openapi3_writes_yaml() {
    let h = harness();
    let _ws = create_workspace(&h.main, "Interop");
    let collection = create(&h.main, json!("Workspace"), "Collection", "Users");
    let request = create(
        &h.main,
        json!({ "Collection": collection }),
        "Request",
        "List users",
    );
    ok(
        &h.main,
        "request_edit",
        json!({ "id": request, "edit": { "Url": "https://api.x/users" } }),
    );
    ok(&h.main, "request_save", json!({ "id": request }));
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("users.openapi.yaml");
    let saved = ok(
        &h.main,
        "collection_export",
        json!({ "id": collection, "format": "openapi3", "path": path }),
    );
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.starts_with("openapi: 3.0.3"), "{written}");
    assert_eq!(saved["bytes"].as_u64(), Some(written.len() as u64));
    assert!(saved["warnings"].is_array(), "{saved}");
}
