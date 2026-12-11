//! Batch import commands through the Tauri adapter on `MockRuntime` with the real
//! capabilities and a real engine: preview of paths or pasted text into one
//! `ImportBatch`, commit by item key, and coded IPC errors.
//!
//! | Clause | Test |
//! |--------|------|
//! | AC-12.b | `drop_folder_previews_three_sources_and_commits_three_collections` |
//! | AC-12.b | `pasted_text_is_one_source_without_path` |
//! | AC-12.b | `unreadable_path_is_a_source_error_not_an_ipc_error` |
//! | AC-12.c | `empty_include_is_nothing_selected` |
//! | AC-12.c | `unknown_include_key_is_unknown_item_with_key` |
//! | AC-12.c | `no_paths_is_no_sources` |
//! | AC-12.a | `preview_file_command_is_gone` |
//!
//! Relies on the engine batch contract: `import_preview_paths(paths)` /
//! `import_preview_text(text) -> ImportBatch { id, inputs, sources, .. }`, each
//! `ImportSource { path, items, format, error, .. }` with exactly one of `format` /
//! `error` set (a per-file failure is a source error, not a call error) and `path`
//! empty for pasted text; `import_commit(id, parent, include, expected_vars_revision)`
//! fails with `import.nothing_selected` (empty `include`) or `import.unknown_item {key}`;
//! no paths fails with `import.no_sources`; IPC errors are `{code, message, detail?}`;
//! `parent` serializes as `"Workspace"` / `{"Collection": id}` / `{"Folder": id}`.

#[path = "../../../crates/import/tests/acceptance_m4c/drop.rs"]
mod drop;
#[path = "acceptance_m4c/support.rs"]
mod support;

use serde_json::{Value, json};

use support::*;

/// Commits `include` of `batch` under the workspace root at the current revision.
fn commit(w: &Window, batch: &Value, include: Value) -> Result<Value, Value> {
    invoke(
        w,
        "import_commit",
        json!({
            "id": batch["id"],
            "parent": "Workspace",
            "include": include,
            "expectedVarsRevision": revision(w),
        }),
    )
}

/// A window bound to a fresh empty workspace, with the pending batch of `paths`.
fn previewed(paths: &[&str]) -> (Harness, WsDir, Value) {
    let h = harness();
    let ws = create_workspace(&h.main, "Interop");
    let batch = ok(&h.main, "import_preview_paths", json!({ "paths": paths }));
    (h, ws, batch)
}

fn swagger_batch() -> (tempfile::TempDir, Harness, WsDir, Value) {
    let tmp = tempfile::tempdir().unwrap();
    let swagger = drop::write_drop(tmp.path()).join("swagger.json");
    let (h, ws, batch) = previewed(&[swagger.to_str().unwrap()]);
    (tmp, h, ws, batch)
}

#[test]
fn drop_folder_previews_three_sources_and_commits_three_collections() {
    let tmp = tempfile::tempdir().unwrap();
    let drop = drop::write_drop(tmp.path());
    let (h, _ws, batch) = previewed(&[drop.to_str().unwrap()]);
    let sources = batch["sources"].as_array().expect("ImportBatch.sources");
    assert_eq!(sources.len(), 3, "{batch}");

    let report = commit(&h.main, &batch, json!(keys(&batch))).unwrap();
    let created = report["created"].as_array().expect("ImportReport.created");
    assert_eq!(created.len(), 3, "{report}");
}

#[test]
fn pasted_text_is_one_source_without_path() {
    let h = harness();
    let _ws = create_workspace(&h.main, "Interop");
    let batch = ok(
        &h.main,
        "import_preview_text",
        json!({ "text": "curl https://x.test/ping" }),
    );
    let sources = batch["sources"].as_array().expect("ImportBatch.sources");
    assert_eq!(sources.len(), 1, "{batch}");
    let path = sources[0]["path"].as_str().unwrap_or_default();
    assert!(path.is_empty(), "pasted text has a file path: {batch}");
}

#[test]
fn unreadable_path_is_a_source_error_not_an_ipc_error() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("missing.json");
    let (_h, _ws, batch) = previewed(&[missing.to_str().unwrap()]);
    let sources = batch["sources"].as_array().expect("ImportBatch.sources");
    assert_eq!(sources.len(), 1, "{batch}");
    assert!(sources[0]["error"].is_object(), "no source error: {batch}");
}

#[test]
fn empty_include_is_nothing_selected() {
    let (_tmp, h, _ws, batch) = swagger_batch();
    let e = commit(&h.main, &batch, json!([])).unwrap_err();
    assert_eq!(e["code"], "import.nothing_selected", "{e}");
    assert!(e["message"].is_string(), "{e}");
}

#[test]
fn unknown_include_key_is_unknown_item_with_key() {
    let (_tmp, h, _ws, batch) = swagger_batch();
    let e = commit(&h.main, &batch, json!(["nope"])).unwrap_err();
    assert_eq!(e["code"], "import.unknown_item", "{e}");
    assert_eq!(e["detail"]["key"], "nope", "{e}");
}

#[test]
fn no_paths_is_no_sources() {
    let h = harness();
    let _ws = create_workspace(&h.main, "Interop");
    let e = err(&h.main, "import_preview_paths", json!({ "paths": [] }));
    assert_eq!(e["code"], "import.no_sources", "{e}");
    assert!(e["message"].is_string(), "{e}");
}

#[test]
fn preview_file_command_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let swagger = drop::write_drop(tmp.path()).join("swagger.json");
    let h = harness();
    let _ws = create_workspace(&h.main, "Interop");
    let e = invoke(&h.main, "import_preview_file", json!({ "path": swagger }));
    assert!(e.is_err(), "import_preview_file still answers: {e:?}");
}
