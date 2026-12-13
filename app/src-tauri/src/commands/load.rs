//! Load test commands of the LoadTest window: check, start, cancel, export, saved
//! load tests.

use sendrook_model::{
    ErrorInfo, Id, LoadPlan, LoadSpec, ReportFile, ReportKind, RunTarget, SavedLoadTest,
};

use super::not_wired;

/// The plan `spec` gives for `target` (configuration and caps checked).
#[tauri::command]
#[specta::specta]
pub async fn load_check(target: RunTarget, spec: LoadSpec) -> Result<LoadPlan, ErrorInfo> {
    let _ = (target, spec);
    Err(not_wired("load_check"))
}

/// Starts a load test of `target`; progress goes to `load://<run_id>`.
#[tauri::command]
#[specta::specta]
pub async fn load_start(
    run_id: String,
    target: RunTarget,
    spec: LoadSpec,
) -> Result<(), ErrorInfo> {
    let _ = (run_id, target, spec);
    Err(not_wired("load_start"))
}

/// Cancels the load test of the calling window; `false` when none runs.
#[tauri::command]
#[specta::specta]
pub async fn load_cancel() -> Result<bool, ErrorInfo> {
    Err(not_wired("load_cancel"))
}

/// File name of the `kind` report of the last load test.
#[tauri::command]
#[specta::specta]
pub async fn load_report_name(kind: ReportKind) -> Result<String, ErrorInfo> {
    let _ = kind;
    Err(not_wired("load_report_name"))
}

/// Writes the `kind` report of the last load test to `path` (default location when
/// `None`) and returns the path written.
#[tauri::command]
#[specta::specta]
pub async fn load_export(kind: ReportKind, path: Option<String>) -> Result<String, ErrorInfo> {
    let _ = (kind, path);
    Err(not_wired("load_export"))
}

/// Load reports saved in the workspace.
#[tauri::command]
#[specta::specta]
pub async fn load_report_list() -> Result<Vec<ReportFile>, ErrorInfo> {
    Err(not_wired("load_report_list"))
}

/// Opens the saved load report `name`.
#[tauri::command]
#[specta::specta]
pub async fn load_report_open(name: String) -> Result<(), ErrorInfo> {
    let _ = name;
    Err(not_wired("load_report_open"))
}

/// Saved load tests of the workspace.
#[tauri::command]
#[specta::specta]
pub async fn load_test_list() -> Result<Vec<SavedLoadTest>, ErrorInfo> {
    Err(not_wired("load_test_list"))
}

/// Saves `test` (new or replacing the one with its id) and returns it as stored.
#[tauri::command]
#[specta::specta]
pub async fn load_test_save(test: SavedLoadTest) -> Result<SavedLoadTest, ErrorInfo> {
    let _ = test;
    Err(not_wired("load_test_save"))
}

/// Deletes the saved load test `id`.
#[tauri::command]
#[specta::specta]
pub async fn load_test_delete(id: Id) -> Result<(), ErrorInfo> {
    let _ = id;
    Err(not_wired("load_test_delete"))
}
