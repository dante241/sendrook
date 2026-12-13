//! Live WebSocket/SSE sessions of a tab; events go out as `session://<tab_id>`
//! (`SessionEvent`).

use std::collections::BTreeMap;

use sendrook_model::{ErrorInfo, Id, MessageBody, OutgoingMessage};
use tauri::{Runtime, WebviewWindow};

use crate::internal;

const NOT_YET: &str = "sessions are not available yet";

#[tauri::command]
#[specta::specta]
pub async fn session_open<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    id: Id,
    prompt_answers: BTreeMap<String, String>,
    remember: bool,
) -> Result<(), ErrorInfo> {
    let _ = (window, tab_id, id, prompt_answers, remember);
    Err(internal(NOT_YET))
}

#[tauri::command]
#[specta::specta]
pub async fn session_send<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    message: OutgoingMessage,
) -> Result<(), ErrorInfo> {
    let _ = (window, tab_id, message);
    Err(internal(NOT_YET))
}

#[tauri::command]
#[specta::specta]
pub async fn session_close<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<(), ErrorInfo> {
    let _ = (window, tab_id);
    Err(internal(NOT_YET))
}

#[tauri::command]
#[specta::specta]
pub async fn session_message<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    seq: u64,
) -> Result<MessageBody, ErrorInfo> {
    let _ = (window, tab_id, seq);
    Err(internal(NOT_YET))
}

#[tauri::command]
#[specta::specta]
pub async fn session_clear<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<(), ErrorInfo> {
    let _ = (window, tab_id);
    Err(internal(NOT_YET))
}
