use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{
    AutoHeader, ConflictChoice, Diagnostic, ErrorInfo, Id, KeyValue, RawLang, RequestDraft,
    RequestEdit, ResponseEvent,
};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use crate::{AppState, check_tab, error_info, internal};

#[tauri::command]
#[specta::specta]
pub async fn request_get(state: State<'_, AppState>, id: Id) -> Result<RequestDraft, ErrorInfo> {
    state.engine.request(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_edit(
    state: State<'_, AppState>,
    id: Id,
    edit: RequestEdit,
) -> Result<RequestDraft, ErrorInfo> {
    state
        .engine
        .edit_request(id, edit)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_save(state: State<'_, AppState>, id: Id) -> Result<RequestDraft, ErrorInfo> {
    state.engine.save_request(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_discard(
    state: State<'_, AppState>,
    id: Id,
) -> Result<RequestDraft, ErrorInfo> {
    state.engine.discard_draft(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_resolve_conflict(
    state: State<'_, AppState>,
    id: Id,
    choice: ConflictChoice,
) -> Result<RequestDraft, ErrorInfo> {
    state
        .engine
        .resolve_conflict(id, choice)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_auto_headers(
    state: State<'_, AppState>,
    id: Id,
) -> Result<Vec<AutoHeader>, ErrorInfo> {
    state.engine.auto_headers(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_bulk_to_text(rows: Vec<KeyValue>) -> Result<String, ErrorInfo> {
    Ok(Engine::bulk_to_text(&rows))
}

#[tauri::command]
#[specta::specta]
pub async fn request_bulk_from_text(text: String) -> Result<Vec<KeyValue>, ErrorInfo> {
    Ok(Engine::bulk_from_text(&text))
}

#[tauri::command]
#[specta::specta]
pub async fn request_format_body(
    state: State<'_, AppState>,
    lang: RawLang,
    text: String,
) -> Result<String, ErrorInfo> {
    state
        .engine
        .format_body(lang, text)
        .await
        .map_err(error_info)
}

/// Replaces the request with the parsed cURL command, keeping its id and name.
#[tauri::command]
#[specta::specta]
pub async fn request_import_curl(
    state: State<'_, AppState>,
    id: Id,
    text: String,
) -> Result<(RequestDraft, Vec<Diagnostic>), ErrorInfo> {
    state
        .engine
        .import_curl(id, &text)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_export_curl(state: State<'_, AppState>, id: Id) -> Result<String, ErrorInfo> {
    state.engine.export_curl(id).await.map_err(error_info)
}

/// Starts sending; progress arrives as `response://<tab_id>` events: `Started`, then
/// exactly one of `Completed`, `Cancelled`, `Failed`. A send already running in the
/// tab is cancelled.
#[tauri::command]
#[specta::specta]
pub async fn request_send<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    tab_id: String,
    id: Id,
) -> Result<(), ErrorInfo> {
    check_tab(&tab_id)?;
    let cancel = CancellationToken::new();
    if let Some(previous) = state.inflight().insert(tab_id.clone(), cancel.clone()) {
        previous.cancel();
    }
    let event = format!("response://{tab_id}");
    app.emit(&event, ResponseEvent::Started).map_err(internal)?;
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn(finish_send(app, engine, tab_id, id, cancel));
    Ok(())
}

async fn finish_send<R: Runtime>(
    app: AppHandle<R>,
    engine: Arc<Engine>,
    tab_id: String,
    id: Id,
    cancel: CancellationToken,
) {
    let outcome = match engine.send_for_tab(&tab_id, id, cancel.clone()).await {
        Ok(Some(view)) => ResponseEvent::Completed(view),
        Ok(None) => ResponseEvent::Cancelled,
        Err(e) => ResponseEvent::Failed(error_info(e)),
    };
    // A cancelled token was already removed by `request_cancel` or replaced by a newer send.
    if !cancel.is_cancelled() {
        app.state::<AppState>().inflight().remove(&tab_id);
    }
    let _ = app.emit(&format!("response://{tab_id}"), outcome);
}

/// Cancels the send running in the tab; `false` when none is.
#[tauri::command]
#[specta::specta]
pub async fn request_cancel(state: State<'_, AppState>, tab_id: String) -> Result<bool, ErrorInfo> {
    check_tab(&tab_id)?;
    let running = state.inflight().remove(&tab_id);
    Ok(running.map(|token| token.cancel()).is_some())
}
