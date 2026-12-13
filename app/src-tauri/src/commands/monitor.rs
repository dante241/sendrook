//! Monitor and run history commands.

use sendrook_model::{
    ErrorInfo, Id, Monitor, MonitorStatus, RunQuery, RunRecord, RunRecordSummary,
};

use tauri::{Runtime, WebviewWindow};

use super::not_wired;
use crate::error_info;
use crate::windows::engine;

/// Monitors of the workspace with their last run and next fire time.
#[tauri::command]
#[specta::specta]
pub async fn monitor_list() -> Result<Vec<MonitorStatus>, ErrorInfo> {
    Err(not_wired("monitor_list"))
}

/// Saves `monitor` (new or replacing the one with its id) and returns it as stored.
#[tauri::command]
#[specta::specta]
pub async fn monitor_save(monitor: Monitor) -> Result<Monitor, ErrorInfo> {
    let _ = monitor;
    Err(not_wired("monitor_save"))
}

/// Deletes monitor `id`.
#[tauri::command]
#[specta::specta]
pub async fn monitor_delete(id: Id) -> Result<(), ErrorInfo> {
    let _ = id;
    Err(not_wired("monitor_delete"))
}

/// Mutes the failure notifications of monitor `id`.
#[tauri::command]
#[specta::specta]
pub async fn monitor_mute(id: Id) -> Result<(), ErrorInfo> {
    let _ = id;
    Err(not_wired("monitor_mute"))
}

/// Shows run `run_id` of monitor `monitor_id` in the LoadTest window; returns its label.
#[tauri::command]
#[specta::specta]
pub async fn monitor_show_run(monitor_id: Id, run_id: Id) -> Result<String, ErrorInfo> {
    let _ = (monitor_id, run_id);
    Err(not_wired("monitor_show_run"))
}

/// Recorded runs of the workspace matching `query`, newest first.
#[tauri::command]
#[specta::specta]
pub async fn run_history_list<R: Runtime>(
    window: WebviewWindow<R>,
    query: RunQuery,
) -> Result<Vec<RunRecordSummary>, ErrorInfo> {
    let engine = engine(&window)?;
    engine.run_history_list(query).await.map_err(error_info)
}

/// The recorded run `id` with its report.
#[tauri::command]
#[specta::specta]
pub async fn run_history_get<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<RunRecord, ErrorInfo> {
    engine(&window)?
        .run_history_get(id)
        .await
        .map_err(error_info)
}
