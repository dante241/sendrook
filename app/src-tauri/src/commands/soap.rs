//! SOAP operations of a request's WSDL and their sample envelopes; sending goes through
//! `request_send` like HTTP.

use sendrook_model::{ErrorInfo, Id, Request, RequestEdit, SendContext, SoapServices};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

/// Makes the engine's draft of `id` carry what `draft` holds for the WSDL and its
/// endpoint (URL, headers, SOAP block).
async fn adopt(
    engine: &sendrook_engine::Engine,
    id: Id,
    draft: Option<Request>,
) -> Result<(), ErrorInfo> {
    let Some(d) = draft else { return Ok(()) };
    for edit in [
        RequestEdit::Url(d.url),
        RequestEdit::Headers(d.headers),
        RequestEdit::Soap(d.soap),
    ] {
        engine.edit_request(id, edit).await.map_err(error_info)?;
    }
    Ok(())
}

/// The services of SOAP request `id`'s WSDL, cached unless `refresh`; `draft` (URL,
/// headers, SOAP block) is applied to the engine draft first, `None` uses the engine draft.
#[tauri::command]
#[specta::specta]
pub async fn soap_operations<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    refresh: bool,
    draft: Option<Request>,
) -> Result<SoapServices, ErrorInfo> {
    let engine = engine(&window)?;
    adopt(&engine, id, draft).await?;
    (engine
        .soap_operations(id, &SendContext::default(), refresh)
        .await)
        .map_err(error_info)
}

/// Sample envelope of `operation` of `service`/`port` in request `id`'s WSDL; `draft` is
/// applied to the engine draft first, `None` uses the engine draft.
#[tauri::command]
#[specta::specta]
pub async fn soap_envelope<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    service: String,
    port: String,
    operation: String,
    draft: Option<Request>,
) -> Result<String, ErrorInfo> {
    let engine = engine(&window)?;
    adopt(&engine, id, draft).await?;
    (engine
        .soap_envelope(id, &SendContext::default(), &service, &port, &operation)
        .await)
        .map_err(error_info)
}
