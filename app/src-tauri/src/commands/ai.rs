//! Assistant commands: prepare a preview, send it as a stream (`ai://<stream_id>`
//! events carrying `AiEvent`, to the calling window only), cancel it, the key state,
//! the model list and the connection test of a provider, and opening a generated request.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use sendrook_ai::AiService;
use sendrook_engine::{CancellationToken, EngineError, mpsc};
use sendrook_model::{
    AiAsk, AiConnection, AiEvent, AiModels, AiPreview, AiProvider, ErrorInfo, Id, Request,
    RequestDraft,
};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::windows::{emit_to, engine, workspace_engine};
use crate::{AppState, check_tab, error_info};

/// Capacity of the event channel of one stream.
const AI_EVENTS: usize = 64;

/// The assistant stream of each window, by label: its stream id and what cancels it.
/// A window streams one reply at a time.
#[derive(Default)]
pub(crate) struct AiStreams(Mutex<HashMap<String, (String, CancellationToken)>>);

impl AiStreams {
    /// Reserves the slot of `label` for `stream_id`; `ai.busy` while one streams.
    fn reserve(&self, label: &str, stream_id: &str) -> Result<CancellationToken, ErrorInfo> {
        let mut streams = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if streams.contains_key(label) {
            return Err(error_info(EngineError::AiBusy));
        }
        let cancel = CancellationToken::new();
        streams.insert(label.to_owned(), (stream_id.to_owned(), cancel.clone()));
        Ok(cancel)
    }

    /// Frees the slot of `label` when it still holds `stream_id`.
    fn end(&self, label: &str, stream_id: &str) {
        let mut streams = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if streams.get(label).is_some_and(|(id, _)| id == stream_id) {
            streams.remove(label);
        }
    }

    /// Cancels the stream of `label`, if any, and frees its slot.
    pub(crate) fn release(&self, label: &str) {
        let mut streams = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, cancel)) = streams.remove(label) {
            cancel.cancel();
        }
    }

    /// Cancels stream `stream_id` of `label`; `false` when it does not run.
    fn cancel(&self, label: &str, stream_id: &str) -> bool {
        let streams = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let running = streams.get(label).filter(|(id, _)| id == stream_id);
        running.map(|(_, cancel)| cancel.cancel()).is_some()
    }
}

/// The assistant of the app; `ai.disabled` when the app runs without one.
fn assistant<R: Runtime>(window: &WebviewWindow<R>) -> Result<Arc<AiService>, ErrorInfo> {
    (window.state::<AppState>().ai.clone()).ok_or_else(|| error_info(EngineError::AiDisabled))
}

/// The preview of exactly what [`ai_send`] would transmit for `ask`; no network IO.
#[tauri::command]
#[specta::specta]
pub async fn ai_prepare<R: Runtime>(
    window: WebviewWindow<R>,
    ask: AiAsk,
) -> Result<AiPreview, ErrorInfo> {
    let ai = assistant(&window)?;
    let engine = engine(&window)?;
    let origin = Some(window.label().to_owned());
    ai.ai_prepare_from(&engine, ask, origin)
        .await
        .map_err(error_info)
}

/// The preview of the next round of conversation `conversation_id` of the calling
/// window, after its tool results; no network IO.
#[tauri::command]
#[specta::specta]
pub async fn ai_continue<R: Runtime>(
    window: WebviewWindow<R>,
    conversation_id: String,
) -> Result<AiPreview, ErrorInfo> {
    let ai = assistant(&window)?;
    let engine = engine(&window)?;
    ai.ai_continue(&engine, Some(window.label()), &conversation_id)
        .await
        .map_err(error_info)
}

/// Drops conversation `conversation_id` of the calling window; `true` when it existed.
#[tauri::command]
#[specta::specta]
pub async fn ai_conversation_end<R: Runtime>(
    window: WebviewWindow<R>,
    conversation_id: String,
) -> Result<bool, ErrorInfo> {
    let ai = assistant(&window)?;
    let engine = engine(&window)?;
    Ok(ai.conversation_end(&engine, Some(window.label()), &conversation_id))
}

// An error before the request is on the wire rejects with no event; otherwise the
// command resolves once the ending event (`done`, `failed`, `cancelled`,
// `awaiting_continue`) went out.
/// Sends preview `preview_id`, streaming the reply to the calling window as
/// `ai://<stream_id>`; `ai.busy` while the window streams another reply.
#[tauri::command]
#[specta::specta]
pub async fn ai_send<R: Runtime>(
    window: WebviewWindow<R>,
    preview_id: String,
    stream_id: String,
) -> Result<(), ErrorInfo> {
    check_tab(&stream_id)?;
    let ai = assistant(&window)?;
    let engine = engine(&window)?;
    let (state, label) = (window.state::<AppState>(), window.label().to_owned());
    let cancel = state.ai_streams.reserve(&label, &stream_id)?;
    let (events, received) = mpsc::channel(AI_EVENTS);
    let app = window.app_handle().clone();
    let name = format!("ai://{stream_id}");
    let forwarding = tauri::async_runtime::spawn(forward(app, label.clone(), name, received));
    let origin = Some(label.clone());
    let sent = (ai.ai_send_from(&engine, &preview_id, origin, events, cancel)).await;
    let _ = forwarding.await;
    state.ai_streams.end(&label, &stream_id);
    sent.map_err(error_info)
}

/// Emits every event of `received` to window `label` as `name`, until the sender is gone.
async fn forward<R: Runtime>(
    app: AppHandle<R>,
    label: String,
    name: String,
    mut received: mpsc::Receiver<AiEvent>,
) {
    while let Some(event) = received.recv().await {
        let _ = emit_to(&app, &label, &name, event);
    }
}

/// Cancels stream `stream_id` of the calling window; `false` when it does not run.
#[tauri::command]
#[specta::specta]
pub async fn ai_cancel<R: Runtime>(
    window: WebviewWindow<R>,
    stream_id: String,
) -> Result<bool, ErrorInfo> {
    let state = window.state::<AppState>();
    Ok(state.ai_streams.cancel(window.label(), &stream_id))
}

/// Whether the API key of `provider` is stored (`false` for Ollama, which has none).
#[tauri::command]
#[specta::specta]
pub async fn ai_key_state<R: Runtime>(
    window: WebviewWindow<R>,
    provider: AiProvider,
) -> Result<bool, ErrorInfo> {
    let ai = assistant(&window)?;
    let engine = workspace_engine(&window)?;
    ai.ai_key_state(&engine, provider).await.map_err(error_info)
}

/// Opens the generated `request` as a new unsaved draft under `parent`; nothing is sent.
#[tauri::command]
#[specta::specta]
pub async fn ai_open_request<R: Runtime>(
    window: WebviewWindow<R>,
    request: Request,
    parent: Option<Id>,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?
        .open_unsaved(request, parent)
        .await
        .map_err(error_info)
}

/// Models `provider` lists next to the configured ones; settings are not written.
#[tauri::command]
#[specta::specta]
pub async fn ai_models<R: Runtime>(
    window: WebviewWindow<R>,
    provider: AiProvider,
) -> Result<AiModels, ErrorInfo> {
    let ai = assistant(&window)?;
    let engine = workspace_engine(&window)?;
    ai.ai_models(&engine, provider).await.map_err(error_info)
}

/// One minimal chat request to `provider` with its default model, no workspace data.
#[tauri::command]
#[specta::specta]
pub async fn ai_test_connection<R: Runtime>(
    window: WebviewWindow<R>,
    provider: AiProvider,
) -> Result<AiConnection, ErrorInfo> {
    let ai = assistant(&window)?;
    let engine = workspace_engine(&window)?;
    ai.ai_test_connection(&engine, provider)
        .await
        .map_err(error_info)
}
