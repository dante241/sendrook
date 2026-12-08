use std::path::PathBuf;

use sendrook_model::{DocsPage, ErrorInfo, ExportFormat, ExportSaved, Id};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

/// Up to `count` docs entries of collection `id` in tree order, from `cursor`.
#[tauri::command]
#[specta::specta]
pub async fn collection_docs<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    cursor: Option<u64>,
    count: u32,
) -> Result<DocsPage, ErrorInfo> {
    engine(&window)?
        .collection_docs(id, cursor, count)
        .await
        .map_err(error_info)
}

/// Collection or folder `id` exported in `format` to the file `path`.
#[tauri::command]
#[specta::specta]
pub async fn collection_export<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    format: ExportFormat,
    path: String,
) -> Result<ExportSaved, ErrorInfo> {
    engine(&window)?
        .export_items_to(id, format, PathBuf::from(path))
        .await
        .map_err(error_info)
}
