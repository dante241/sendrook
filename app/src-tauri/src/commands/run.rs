//! Runs of a collection, folder or request from the runner window. Progress of a run
//! arrives as `run://<run_id>` events carrying `RunProgress`.

use sendrook_model::{ErrorInfo, ReportKind, RunDataPreview, RunPlan, RunStartOptions, RunTarget};

use crate::internal;

/// The error of a run command whose engine side is not wired yet.
fn unavailable(cmd: &str) -> ErrorInfo {
    internal(format!("{cmd} is not available"))
}

/// What a run of `target` would send, in run order.
#[tauri::command]
#[specta::specta]
pub async fn run_plan(target: RunTarget) -> Result<RunPlan, ErrorInfo> {
    let _ = target;
    Err(unavailable("run_plan"))
}

/// File name and row count of the data file at `path`.
#[tauri::command]
#[specta::specta]
pub async fn run_data_load(path: String) -> Result<RunDataPreview, ErrorInfo> {
    let _ = path;
    Err(unavailable("run_data_load"))
}

/// Starts a run of `target`; progress goes to `run://<run_id>`.
#[tauri::command]
#[specta::specta]
pub async fn run_start(
    run_id: String,
    target: RunTarget,
    options: RunStartOptions,
) -> Result<(), ErrorInfo> {
    let _ = (run_id, target, options);
    Err(unavailable("run_start"))
}

/// Cancels the run of the calling window; `false` when none runs.
#[tauri::command]
#[specta::specta]
pub async fn run_cancel() -> Result<bool, ErrorInfo> {
    Err(unavailable("run_cancel"))
}

/// File name of the `kind` report of the last run.
#[tauri::command]
#[specta::specta]
pub async fn run_report_name(kind: ReportKind) -> Result<String, ErrorInfo> {
    let _ = kind;
    Err(unavailable("run_report_name"))
}

/// Writes the `kind` report of the last run to `path` (default location when `None`)
/// and returns the path written.
#[tauri::command]
#[specta::specta]
pub async fn run_export(kind: ReportKind, path: Option<String>) -> Result<String, ErrorInfo> {
    let _ = (kind, path);
    Err(unavailable("run_export"))
}
