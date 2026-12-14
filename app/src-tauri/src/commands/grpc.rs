//! gRPC services and message skeletons of a request; calls go through the session
//! commands.

use sendrook_model::{ErrorInfo, GrpcServices, Id, Request, RequestEdit, SendContext};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

/// Makes the engine's draft of `id` carry what `draft` holds for the server and its
/// services (URL, metadata, gRPC block).
async fn adopt(
    engine: &sendrook_engine::Engine,
    id: Id,
    draft: Option<Request>,
) -> Result<(), ErrorInfo> {
    let Some(d) = draft else { return Ok(()) };
    for edit in [
        RequestEdit::Url(d.url),
        RequestEdit::Headers(d.headers),
        RequestEdit::Grpc(d.grpc),
    ] {
        engine.edit_request(id, edit).await.map_err(error_info)?;
    }
    Ok(())
}

/// The services of gRPC request `id`, cached unless `refresh`; `draft` (URL, metadata,
/// gRPC block) is applied to the engine draft first, `None` uses the engine draft.
#[tauri::command]
#[specta::specta]
pub async fn grpc_services<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    refresh: bool,
    draft: Option<Request>,
) -> Result<GrpcServices, ErrorInfo> {
    let engine = engine(&window)?;
    adopt(&engine, id, draft).await?;
    (engine
        .grpc_services(id, &SendContext::default(), refresh)
        .await)
        .map_err(error_info)
}

/// Example JSON message of the input of `method` (`pkg.Service/Method`) of request `id`;
/// `draft` is applied to the engine draft first, `None` uses the engine draft.
#[tauri::command]
#[specta::specta]
pub async fn grpc_skeleton<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    method: String,
    draft: Option<Request>,
) -> Result<String, ErrorInfo> {
    let engine = engine(&window)?;
    adopt(&engine, id, draft).await?;
    (engine
        .grpc_skeleton(id, &SendContext::default(), &method)
        .await)
        .map_err(error_info)
}
