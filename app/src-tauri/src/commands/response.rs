use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_model::{
    DiffPage, DiffPart, ErrorInfo, FilterSpec, Id, ResponseRef, SearchHit, SearchQuery, TextMode,
    TextPage, TransformView,
};
use tauri::{Manager, Runtime, WebviewWindow};

use crate::windows::{engine, tab_engine};
use crate::{AppState, check_tab, error_info};

/// `count` lines of the response body from line `start`, rendered as `mode`.
#[tauri::command]
#[specta::specta]
pub async fn response_text<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    mode: TextMode,
    start: u64,
    count: u32,
) -> Result<TextPage, ErrorInfo> {
    let engine = tab_engine(&window, &tab_id)?;
    engine
        .response_text(&tab_id, mode, start, count)
        .await
        .map_err(error_info)
}

/// Raw body bytes as base64; `len` ≤ 1 MiB.
#[tauri::command]
#[specta::specta]
pub async fn response_bytes<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    offset: u64,
    len: u32,
) -> Result<String, ErrorInfo> {
    let engine = tab_engine(&window, &tab_id)?;
    let bytes = engine.response_bytes(&tab_id, offset, len).await;
    Ok(STANDARD.encode(bytes.map_err(error_info)?))
}

#[tauri::command]
#[specta::specta]
pub async fn response_search<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    query: SearchQuery,
) -> Result<Vec<SearchHit>, ErrorInfo> {
    let engine = tab_engine(&window, &tab_id)?;
    engine
        .response_search(&tab_id, query)
        .await
        .map_err(error_info)
}

/// Writes the body to `path`; returns the byte count.
#[tauri::command]
#[specta::specta]
pub async fn response_save<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    path: String,
) -> Result<u64, ErrorInfo> {
    let engine = tab_engine(&window, &tab_id)?;
    engine
        .save_response_body(&tab_id, Path::new(&path))
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn response_close<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<(), ErrorInfo> {
    check_tab(&tab_id)?;
    let engine = engine(&window)?;
    let state = window.state::<AppState>();
    state.close_tab(window.label(), &tab_id)?;
    engine.close_response(&tab_id);
    Ok(())
}

/// Filters `source` with `spec` as job `job`; `null` when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn response_filter<R: Runtime>(
    window: WebviewWindow<R>,
    job: Id,
    source: ResponseRef,
    spec: FilterSpec,
) -> Result<Option<TransformView>, ErrorInfo> {
    engine(&window)?
        .response_filter(job, source, spec)
        .await
        .map_err(error_info)
}

/// `count` lines of filter result `document` from line `start`.
#[tauri::command]
#[specta::specta]
pub async fn response_filter_text<R: Runtime>(
    window: WebviewWindow<R>,
    document: Id,
    start: u64,
    count: u32,
) -> Result<TextPage, ErrorInfo> {
    engine(&window)?
        .response_filter_text(document, start, count)
        .await
        .map_err(error_info)
}

/// Compares `part` (the bodies when absent) of `current` with `baseline` as job `job`;
/// `null` when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn response_diff<R: Runtime>(
    window: WebviewWindow<R>,
    job: Id,
    current: ResponseRef,
    baseline: ResponseRef,
    part: Option<DiffPart>,
) -> Result<Option<TransformView>, ErrorInfo> {
    engine(&window)?
        .response_diff(job, current, baseline, part.unwrap_or_default())
        .await
        .map_err(error_info)
}

/// `count` rows of diff result `document` from row `start`.
#[tauri::command]
#[specta::specta]
pub async fn response_diff_page<R: Runtime>(
    window: WebviewWindow<R>,
    document: Id,
    start: u64,
    count: u32,
) -> Result<DiffPage, ErrorInfo> {
    engine(&window)?
        .response_diff_page(document, start, count)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn response_document_close<R: Runtime>(
    window: WebviewWindow<R>,
    document: Id,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .response_document_close(document)
        .await
        .map_err(error_info)
}

/// Cancels filter or diff job `job`; false when it is not running.
#[tauri::command]
#[specta::specta]
pub async fn response_transform_cancel<R: Runtime>(
    window: WebviewWindow<R>,
    job: Id,
) -> Result<bool, ErrorInfo> {
    Ok(engine(&window)?.cancel_transform(job))
}
