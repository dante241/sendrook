//! Monitor and run history commands.

use std::path::Path;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{
    ErrorInfo, Id, LoadTestOpen, LoadTestSection, Monitor, MonitorStatus, RunQuery, RunRecord,
    RunRecordSummary,
};
use sendrook_monitor::MonitorEngine;
use tauri::{AppHandle, Runtime, State, WebviewWindow};

use crate::monitors::{Scheduler, now_ms};
use crate::windows::{emit, engine, show_in_load_test};
use crate::{AppState, error_info, internal};

/// How long `monitor_mute` holds back the failure alerts.
const MUTE_MS: u64 = 3_600_000;

/// Monitors of the workspace with their last run and next fire time.
#[tauri::command]
#[specta::specta]
pub async fn monitor_list<R: Runtime>(
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
) -> Result<Vec<MonitorStatus>, ErrorInfo> {
    let engine = engine(&window)?;
    statuses(&engine, &state.monitors).await.map_err(error_info)
}

/// Saves `monitor` (new or replacing the one with its id) and returns it as stored.
#[tauri::command]
#[specta::specta]
pub async fn monitor_save<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    monitor: Monitor,
) -> Result<Monitor, ErrorInfo> {
    let engine = engine(&window)?;
    let saved = engine.save_monitor(monitor).await.map_err(error_info)?;
    changed(&app, &engine)?;
    Ok(saved)
}

/// Deletes monitor `id`.
#[tauri::command]
#[specta::specta]
pub async fn monitor_delete<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    id: Id,
) -> Result<(), ErrorInfo> {
    let engine = engine(&window)?;
    engine.delete_monitor(id).await.map_err(error_info)?;
    changed(&app, &engine)
}

/// Mutes the failure notifications of monitor `id`, whichever workspace it belongs to.
#[tauri::command]
#[specta::specta]
pub async fn monitor_mute<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    id: Id,
) -> Result<(), ErrorInfo> {
    let m = saved_monitor(&state.idle, id)?;
    let until = now_ms() + MUTE_MS;
    (state.idle.mute_saved_monitor(&m, until)).map_err(error_info)?;
    changed(&app, &state.idle)
}

/// Shows run `run_id` of monitor `monitor_id` in the LoadTest window; returns its label.
#[tauri::command]
#[specta::specta]
pub async fn monitor_show_run<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    monitor_id: Id,
    run_id: Id,
) -> Result<String, ErrorInfo> {
    let m = saved_monitor(&state.idle, monitor_id)?;
    let root = Path::new(&m.root);
    let (engine, _) = state.registry.open(root).await.map_err(error_info)?;
    let open = LoadTestOpen {
        target: None,
        section: LoadTestSection::Monitors,
        monitor_id: Some(monitor_id),
        run_id: Some(run_id),
    };
    show_in_load_test(&app, engine, open)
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

/// Monitor `id` among those every workspace has saved; `saved.not_found` when none has it.
fn saved_monitor(engine: &Engine, id: Id) -> Result<Monitor, ErrorInfo> {
    engine
        .all_monitors()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| error_info(EngineError::SavedNotFound { id: id.to_string() }))
}

/// Every window gets the new settings as `settings://changed`; the scheduler takes the
/// new monitor list at once.
fn changed<R: Runtime>(app: &AppHandle<R>, engine: &Engine) -> Result<(), ErrorInfo> {
    let snapshot = engine.user_settings_snapshot();
    let state = tauri::Manager::state::<AppState>(app);
    state
        .monitors
        .reload(snapshot.settings.monitors.clone(), now_ms());
    emit(app, "settings://changed", snapshot).map_err(internal)
}

/// Each monitor of `engine`'s workspace with its target label, last run and next time;
/// no last run while the run history is off.
async fn statuses(
    engine: &Engine,
    scheduler: &Scheduler,
) -> Result<Vec<MonitorStatus>, EngineError> {
    let mut out = Vec::new();
    for monitor in engine.monitors() {
        let query = RunQuery {
            monitor_id: Some(monitor.id),
            kind: None,
            limit: 1,
        };
        let last = match engine.run_history_list(query).await {
            Ok(runs) => runs.into_iter().next(),
            Err(EngineError::HistoryUnavailable { .. } | EngineError::HistoryTooNew { .. }) => None,
            Err(e) => return Err(e),
        };
        let target_label = engine
            .target_label(&monitor.target)
            .unwrap_or_else(|_| monitor.target_path.clone());
        let next_unix_ms = scheduler.next_of(monitor.id);
        out.push(MonitorStatus {
            monitor,
            target_label,
            last,
            next_unix_ms,
        });
    }
    Ok(out)
}
