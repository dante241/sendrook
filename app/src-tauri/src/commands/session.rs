//! Live WebSocket/SSE sessions of a tab; events go out as `session://<tab_id>`
//! (`SessionEvent`).

use std::collections::BTreeMap;

use sendrook_model::{
    ErrorInfo, Id, MessageBody, MqttPublish, MqttSubscribe, OutgoingMessage, SioEmit,
};
use tauri::{Manager, Runtime, WebviewWindow};

use crate::commands::request::send_context;
use crate::windows::engine;
use crate::{AppState, check_tab, error_info};

/// Opens request `id` (WebSocket or SSE) as the session of tab `tab_id` and returns once
/// its handshake succeeded; listen to `session://<tab_id>` before calling.
#[tauri::command]
#[specta::specta]
pub async fn session_open<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    id: Id,
    prompt_answers: BTreeMap<String, String>,
    remember: bool,
) -> Result<(), ErrorInfo> {
    check_tab(&tab_id)?;
    let ctx = send_context(&*engine(&window)?, id, prompt_answers, remember).await?;
    let state = window.state::<AppState>();
    (state.open_session(window.app_handle(), window.label(), &tab_id, id, ctx)).await
}

/// Sends `message` on the open session of tab `tab_id`.
#[tauri::command]
#[specta::specta]
pub async fn session_send<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    message: OutgoingMessage,
) -> Result<(), ErrorInfo> {
    let handle = window
        .state::<AppState>()
        .session(window.label(), &tab_id)?;
    handle.send(message).await.map_err(error_info)
}

/// Emits Socket.IO event `emit` on the open session of tab `tab_id`.
#[tauri::command]
#[specta::specta]
pub async fn session_emit<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    emit: SioEmit,
) -> Result<(), ErrorInfo> {
    let handle = window
        .state::<AppState>()
        .session(window.label(), &tab_id)?;
    handle.emit(emit).await.map_err(error_info)
}

/// Publishes MQTT message `publish` on the open session of tab `tab_id`.
#[tauri::command]
#[specta::specta]
pub async fn session_publish<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    publish: MqttPublish,
) -> Result<(), ErrorInfo> {
    let handle = window
        .state::<AppState>()
        .session(window.label(), &tab_id)?;
    handle.publish(publish).await.map_err(error_info)
}

/// Subscribes the open MQTT session of tab `tab_id` to `subscribe`.
#[tauri::command]
#[specta::specta]
pub async fn session_subscribe<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    subscribe: MqttSubscribe,
) -> Result<(), ErrorInfo> {
    let handle = window
        .state::<AppState>()
        .session(window.label(), &tab_id)?;
    handle.subscribe(subscribe).await.map_err(error_info)
}

/// Unsubscribes the open MQTT session of tab `tab_id` from topic filter `filter`.
#[tauri::command]
#[specta::specta]
pub async fn session_unsubscribe<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    filter: String,
) -> Result<(), ErrorInfo> {
    let handle = window
        .state::<AppState>()
        .session(window.label(), &tab_id)?;
    handle.unsubscribe(filter).await.map_err(error_info)
}

/// Half-closes the request stream of the gRPC session of tab `tab_id`.
#[tauri::command]
#[specta::specta]
pub async fn session_end<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<(), ErrorInfo> {
    let handle = window
        .state::<AppState>()
        .session(window.label(), &tab_id)?;
    handle.end_stream().await.map_err(error_info)
}

/// Closes the session of tab `tab_id`, or cancels its handshake, and returns once it
/// ended.
#[tauri::command]
#[specta::specta]
pub async fn session_close<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<(), ErrorInfo> {
    let state = window.state::<AppState>();
    state.close_session(window.label(), &tab_id).await
}

/// Full body of logged message `seq` of tab `tab_id` (up to 2 MiB).
#[tauri::command]
#[specta::specta]
pub async fn session_message<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    seq: u64,
) -> Result<MessageBody, ErrorInfo> {
    window
        .state::<AppState>()
        .check_owner(window.label(), &tab_id)?;
    (engine(&window)?.session_message(&tab_id, seq)).map_err(error_info)
}

/// Empties the message log of tab `tab_id`.
#[tauri::command]
#[specta::specta]
pub async fn session_clear<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<(), ErrorInfo> {
    window
        .state::<AppState>()
        .check_owner(window.label(), &tab_id)?;
    (engine(&window)?.clear_session_log(&tab_id)).map_err(error_info)
}
