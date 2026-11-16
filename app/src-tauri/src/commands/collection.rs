use sendrook_model::{DocsPage, ErrorInfo, Id};
use tauri::State;

use crate::{AppState, error_info};

/// Up to `count` docs entries of collection `id` in tree order, from `cursor`.
#[tauri::command]
#[specta::specta]
pub async fn collection_docs(
    state: State<'_, AppState>,
    id: Id,
    cursor: Option<u64>,
    count: u32,
) -> Result<DocsPage, ErrorInfo> {
    let engine = &state.engine;
    engine
        .collection_docs(id, cursor, count)
        .await
        .map_err(error_info)
}
