use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_model::{
    DiffPage, ErrorInfo, FilterSpec, Id, ResponseRef, SearchHit, SearchQuery, TextMode, TextPage,
    TransformView,
};
use tauri::State;

use crate::{AppState, check_tab, error_info};

/// `count` lines of the response body from line `start`, rendered as `mode`.
#[tauri::command]
#[specta::specta]
pub async fn response_text(
    state: State<'_, AppState>,
    tab_id: String,
    mode: TextMode,
    start: u64,
    count: u32,
) -> Result<TextPage, ErrorInfo> {
    check_tab(&tab_id)?;
    let engine = &state.engine;
    engine
        .response_text(&tab_id, mode, start, count)
        .await
        .map_err(error_info)
}

/// Raw body bytes as base64; `len` ≤ 1 MiB.
#[tauri::command]
#[specta::specta]
pub async fn response_bytes(
    state: State<'_, AppState>,
    tab_id: String,
    offset: u64,
    len: u32,
) -> Result<String, ErrorInfo> {
    check_tab(&tab_id)?;
    let bytes = state.engine.response_bytes(&tab_id, offset, len).await;
    Ok(STANDARD.encode(bytes.map_err(error_info)?))
}

#[tauri::command]
#[specta::specta]
pub async fn response_search(
    state: State<'_, AppState>,
    tab_id: String,
    query: SearchQuery,
) -> Result<Vec<SearchHit>, ErrorInfo> {
    check_tab(&tab_id)?;
    state
        .engine
        .response_search(&tab_id, query)
        .await
        .map_err(error_info)
}

/// Writes the body to `path`; returns the byte count.
#[tauri::command]
#[specta::specta]
pub async fn response_save(
    state: State<'_, AppState>,
    tab_id: String,
    path: String,
) -> Result<u64, ErrorInfo> {
    check_tab(&tab_id)?;
    let engine = &state.engine;
    engine
        .save_response_body(&tab_id, Path::new(&path))
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn response_close(state: State<'_, AppState>, tab_id: String) -> Result<(), ErrorInfo> {
    check_tab(&tab_id)?;
    state.engine.close_response(&tab_id);
    Ok(())
}

/// Filters `source` with `spec` as job `job`; `null` when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn response_filter(
    state: State<'_, AppState>,
    job: Id,
    source: ResponseRef,
    spec: FilterSpec,
) -> Result<Option<TransformView>, ErrorInfo> {
    let engine = &state.engine;
    engine
        .response_filter(job, source, spec)
        .await
        .map_err(error_info)
}

/// `count` lines of filter result `document` from line `start`.
#[tauri::command]
#[specta::specta]
pub async fn response_filter_text(
    state: State<'_, AppState>,
    document: Id,
    start: u64,
    count: u32,
) -> Result<TextPage, ErrorInfo> {
    let engine = &state.engine;
    engine
        .response_filter_text(document, start, count)
        .await
        .map_err(error_info)
}

/// Compares `current` with `baseline` as job `job`; `null` when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn response_diff(
    state: State<'_, AppState>,
    job: Id,
    current: ResponseRef,
    baseline: ResponseRef,
) -> Result<Option<TransformView>, ErrorInfo> {
    let engine = &state.engine;
    engine
        .response_diff(job, current, baseline)
        .await
        .map_err(error_info)
}

/// `count` rows of diff result `document` from row `start`.
#[tauri::command]
#[specta::specta]
pub async fn response_diff_page(
    state: State<'_, AppState>,
    document: Id,
    start: u64,
    count: u32,
) -> Result<DiffPage, ErrorInfo> {
    let engine = &state.engine;
    engine
        .response_diff_page(document, start, count)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn response_document_close(
    state: State<'_, AppState>,
    document: Id,
) -> Result<(), ErrorInfo> {
    let engine = &state.engine;
    engine
        .response_document_close(document)
        .await
        .map_err(error_info)
}

/// Cancels filter or diff job `job`; false when it is not running.
#[tauri::command]
#[specta::specta]
pub async fn response_transform_cancel(
    state: State<'_, AppState>,
    job: Id,
) -> Result<bool, ErrorInfo> {
    Ok(state.engine.cancel_transform(job))
}
