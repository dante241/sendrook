use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine, EngineEvent};
use sendrook_model::{ErrorInfo, Id, OAuth2Flow, SendContext, TokenInfo};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use tokio::sync::broadcast::error::RecvError;

use crate::commands::app::open_link;
use crate::windows::{emit_to, engine};
use crate::{OAuth2Progress, error_info};

/// Starts the OAuth2 sign-in of `owner_id` and opens its page in the browser.
#[tauri::command]
#[specta::specta]
pub async fn auth_oauth2_authorize<R: Runtime>(
    window: WebviewWindow<R>,
    owner_id: Id,
) -> Result<OAuth2Flow, ErrorInfo> {
    let engine = engine(&window)?;
    let flow = engine
        .oauth2_authorize(owner_id, SendContext::default())
        .await
        .map_err(error_info)?;
    let url = flow
        .authorize_url
        .as_ref()
        .or(flow.verification_uri.as_ref());
    if let Some(Err(e)) = url.map(|u| open_link(u)) {
        let _ = engine.oauth2_cancel(flow.flow_id).await;
        return Err(e);
    }
    Ok(flow)
}

/// Waits for sign-in `flow_id`; its progress reaches the calling window as `auth://<flow_id>`.
#[tauri::command]
#[specta::specta]
pub async fn auth_oauth2_wait<R: Runtime>(
    window: WebviewWindow<R>,
    flow_id: String,
) -> Result<TokenInfo, ErrorInfo> {
    let engine = engine(&window)?;
    let app = window.app_handle().clone();
    let stop = CancellationToken::new();
    let label = window.label().to_owned();
    let progress = forward_progress(app, &engine, label, flow_id.clone(), stop.clone());
    let out = engine.oauth2_wait(flow_id, CancellationToken::new()).await;
    stop.cancel();
    let _ = progress.await;
    out.map_err(error_info)
}

/// Emits the progress events of `flow_id` to window `label` until `stop`, then the
/// ones already queued (the final `done`/`error` is sent before `oauth2_wait` returns).
fn forward_progress<R: Runtime>(
    app: AppHandle<R>,
    engine: &Arc<Engine>,
    label: String,
    flow_id: String,
    stop: CancellationToken,
) -> tauri::async_runtime::JoinHandle<()> {
    let mut events = engine.subscribe_events();
    let name = format!("auth://{flow_id}");
    tauri::async_runtime::spawn(async move {
        let forward = |event: EngineEvent| {
            if let EngineEvent::OAuth2Progress {
                flow_id: id,
                status,
            } = event
                && id == flow_id
            {
                let payload = OAuth2Progress {
                    flow_id: id,
                    status,
                };
                let _ = emit_to(&app, &label, &name, payload);
            }
        };
        loop {
            tokio::select! {
                biased;
                event = events.recv() => match event {
                    Ok(event) => forward(event),
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                },
                () = stop.cancelled() => {
                    while let Ok(event) = events.try_recv() {
                        forward(event);
                    }
                    break;
                }
            }
        }
    })
}

#[tauri::command]
#[specta::specta]
pub async fn auth_oauth2_cancel<R: Runtime>(
    window: WebviewWindow<R>,
    flow_id: String,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .oauth2_cancel(flow_id)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn auth_oauth2_token_get<R: Runtime>(
    window: WebviewWindow<R>,
    owner_id: Id,
) -> Result<Option<TokenInfo>, ErrorInfo> {
    engine(&window)?
        .oauth2_token_info(owner_id)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn auth_oauth2_token_clear<R: Runtime>(
    window: WebviewWindow<R>,
    owner_id: Id,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .oauth2_token_clear(owner_id)
        .await
        .map_err(error_info)
}
