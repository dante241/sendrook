use sendrook_model::{ConsoleEntry, ConsoleFilter, ConsoleSnapshot, ErrorInfo, Id};
use tauri::State;

use crate::{AppState, error_info};

/// Console entries matching `filter`, with the revision they were read at.
#[tauri::command]
#[specta::specta]
pub async fn console_list(
    state: State<'_, AppState>,
    filter: ConsoleFilter,
) -> Result<ConsoleSnapshot, ErrorInfo> {
    Ok(state.idle.console_list(filter))
}

#[tauri::command]
#[specta::specta]
pub async fn console_get(state: State<'_, AppState>, id: Id) -> Result<ConsoleEntry, ErrorInfo> {
    state.idle.console_get(id).map_err(error_info)
}

/// Removes every entry; returns the new revision.
#[tauri::command]
#[specta::specta]
pub async fn console_clear(state: State<'_, AppState>) -> Result<u64, ErrorInfo> {
    Ok(state.idle.console_clear())
}

/// Entries `ids` (redacted, in that order) as a JSON array for the clipboard.
#[tauri::command]
#[specta::specta]
pub async fn console_copy(state: State<'_, AppState>, ids: Vec<Id>) -> Result<String, ErrorInfo> {
    state.idle.console_copy(ids).map_err(error_info)
}
