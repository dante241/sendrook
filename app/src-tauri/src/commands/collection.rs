use sendrook_model::{DocsPage, ErrorInfo, Id};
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
