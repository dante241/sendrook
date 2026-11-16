use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{
    AutoHeader, ConflictChoice, Diagnostic, ErrorInfo, Id, KeyValue, RawLang, RequestDraft,
    RequestEdit, ResponseEvent,
};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::windows::{emit_to, engine};
use crate::{AppState, check_tab, error_info, internal};

#[tauri::command]
#[specta::specta]
pub async fn request_get<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?.request(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_edit<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    edit: RequestEdit,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?
        .edit_request(id, edit)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_save<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?.save_request(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_discard<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?.discard_draft(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_resolve_conflict<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    choice: ConflictChoice,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?
        .resolve_conflict(id, choice)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_auto_headers<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<Vec<AutoHeader>, ErrorInfo> {
    engine(&window)?.auto_headers(id).await.map_err(error_info)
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
pub async fn request_format_body<R: Runtime>(
    window: WebviewWindow<R>,
    lang: RawLang,
    text: String,
) -> Result<String, ErrorInfo> {
    engine(&window)?
        .format_body(lang, text)
        .await
        .map_err(error_info)
}

/// Replaces the request with the parsed cURL command, keeping its id and name.
#[tauri::command]
#[specta::specta]
pub async fn request_import_curl<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    text: String,
) -> Result<(RequestDraft, Vec<Diagnostic>), ErrorInfo> {
    engine(&window)?
        .import_curl(id, &text)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_export_curl<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<String, ErrorInfo> {
    engine(&window)?.export_curl(id).await.map_err(error_info)
}

/// Starts sending; progress arrives as `response://<tab_id>` events: `Started`, then
/// exactly one of `Completed`, `Cancelled`, `Failed`. A send already running in the
/// tab is cancelled.
#[tauri::command]
#[specta::specta]
pub async fn request_send<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    id: Id,
) -> Result<(), ErrorInfo> {
    check_tab(&tab_id)?;
    let engine = engine(&window)?;
    let cancel = CancellationToken::new();
    let state = window.state::<AppState>();
    let number = state.start_send(window.label(), &tab_id, id, cancel.clone())?;
    let (app, event) = (window.app_handle().clone(), format!("response://{tab_id}"));
    emit_to(&app, window.label(), &event, ResponseEvent::Started).map_err(internal)?;
    tauri::async_runtime::spawn(finish_send(app, engine, tab_id, id, cancel, number));
    Ok(())
}

async fn finish_send<R: Runtime>(
    app: AppHandle<R>,
    engine: Arc<Engine>,
    tab_id: String,
    id: Id,
    cancel: CancellationToken,
    number: u64,
) {
    let outcome = match engine.send_for_tab(&tab_id, id, cancel).await {
        Ok(Some(view)) => ResponseEvent::Completed(view),
        Ok(None) => ResponseEvent::Cancelled,
        Err(e) => ResponseEvent::Failed(error_info(e)),
    };
    let view = match &outcome {
        ResponseEvent::Completed(view) => Some(view),
        _ => None,
    };
    let owner = app.state::<AppState>().end_send(&tab_id, number, view);
    if let Some(owner) = owner {
        let _ = emit_to(&app, &owner, &format!("response://{tab_id}"), outcome);
    }
}

/// Cancels the send running in the tab; `false` when none is.
#[tauri::command]
#[specta::specta]
pub async fn request_cancel<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<bool, ErrorInfo> {
    check_tab(&tab_id)?;
    window
        .state::<AppState>()
        .cancel_send(window.label(), &tab_id)
}
