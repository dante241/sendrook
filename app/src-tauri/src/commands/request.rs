use std::collections::BTreeMap;
use std::sync::Arc;

use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::{
    AutoHeader, ConflictChoice, Diagnostic, EnvironmentSelection, ErrorInfo, GraphqlSchemaInfo, Id,
    InheritedAuth, InheritedHeader, KeyValue, RawLang, RequestConflict, RequestDraft, RequestEdit,
    ResponseEvent, SendContext, Snippet, SnippetLang, UntrustedScripts,
};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use crate::windows::{emit_to, engine};
use crate::{AppState, check_tab, error_info, internal};

#[tauri::command]
#[specta::specta]
pub async fn request_get<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?.request(id).await.map_err(error_info)
}

/// Introspection schema of GraphQL request `id` (cached unless `refresh`).
#[tauri::command]
#[specta::specta]
pub async fn graphql_schema<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    refresh: bool,
) -> Result<GraphqlSchemaInfo, ErrorInfo> {
    let engine = engine(&window)?;
    (engine
        .graphql_schema(id, SendContext::default(), refresh)
        .await)
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_edit<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    edit: RequestEdit,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?
        .edit_request(id, edit)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_save<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?.save_request(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_discard<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?.discard_draft(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_resolve_conflict<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    choice: ConflictChoice,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?
        .resolve_conflict(id, choice)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_conflict_versions<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<RequestConflict, ErrorInfo> {
    engine(&window)?
        .request_conflict(id)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_auto_headers<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<Vec<AutoHeader>, ErrorInfo> {
    engine(&window)?.auto_headers(id).await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn request_bulk_to_text(rows: Vec<KeyValue>) -> Result<String, ErrorInfo> {
    Ok(Engine::bulk_to_text(&rows))
}

#[tauri::command]
#[specta::specta]
pub async fn request_bulk_from_text(text: String) -> Result<Vec<KeyValue>, ErrorInfo> {
    Ok(Engine::bulk_from_text(&text))
}

#[tauri::command]
#[specta::specta]
pub async fn request_format_body<R: Runtime>(
    window: WebviewWindow<R>,
    lang: RawLang,
    text: String,
) -> Result<String, ErrorInfo> {
    engine(&window)?
        .format_body(lang, text)
        .await
        .map_err(error_info)
}

/// Replaces the request with the parsed cURL command, keeping its id and name.
#[tauri::command]
#[specta::specta]
pub async fn request_import_curl<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    text: String,
) -> Result<(RequestDraft, Vec<Diagnostic>), ErrorInfo> {
    engine(&window)?
        .import_curl(id, &text)
        .await
        .map_err(error_info)
}

/// Request `id` as code in `lang`: resolved with the workspace's active environment, or
/// with every `{{…}}` kept as written when `resolve` is false.
#[tauri::command]
#[specta::specta]
pub async fn request_export_snippet<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
    lang: SnippetLang,
    resolve: bool,
) -> Result<Snippet, ErrorInfo> {
    let engine = engine(&window)?;
    let snippet = if resolve {
        engine
            .export_snippet(id, lang, EnvironmentSelection::Active)
            .await
    } else {
        engine.export_snippet_unresolved(id, lang).await
    };
    snippet.map_err(error_info)
}

/// Starts sending; progress arrives as `response://<tab_id>` events: `Started`, then
/// exactly one of `Completed`, `Cancelled`, `Failed`. A send already running in the
/// tab is cancelled. Prompt variables `prompt_answers` lacks (and none remembered
/// answers) fail with `template.prompt_required` before `Started`. The answers live
/// for this send only, or with `remember` for every later send of the workspace until
/// the app quits.
#[tauri::command]
#[specta::specta]
pub async fn request_send<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
    id: Id,
    prompt_answers: BTreeMap<String, String>,
    remember: bool,
) -> Result<(), ErrorInfo> {
    check_tab(&tab_id)?;
    let engine = engine(&window)?;
    let ctx = send_context(&engine, id, prompt_answers, remember).await?;
    let cancel = CancellationToken::new();
    let state = window.state::<AppState>();
    let number = state.start_send(window.label(), &tab_id, id, cancel.clone())?;
    let (app, event) = (window.app_handle().clone(), format!("response://{tab_id}"));
    emit_to(&app, window.label(), &event, ResponseEvent::Started).map_err(internal)?;
    tauri::async_runtime::spawn(finish_send(app, engine, tab_id, id, ctx, cancel, number));
    Ok(())
}

/// The context of one send (scripts of a workspace not trusted yet ask), with the
/// remembered prompt answers; `template.prompt_required` while a prompt variable of `id`
/// (or of a request it depends on) has no answer, then `workspace.trust_required` when
/// the send would run scripts of a workspace not answered yet.
pub(crate) async fn send_context(
    engine: &Engine,
    id: Id,
    prompt_answers: BTreeMap<String, String>,
    remember: bool,
) -> Result<SendContext, ErrorInfo> {
    let prompt_answers =
        (engine.prompt_answers(prompt_answers, remember).await).map_err(error_info)?;
    let ctx = SendContext {
        prompt_answers,
        untrusted_scripts: UntrustedScripts::Ask,
        ..SendContext::default()
    };
    let missing = engine.missing_prompts(id, &ctx).await.map_err(error_info)?;
    if !missing.is_empty() {
        return Err(error_info(EngineError::PromptRequired(missing)));
    }
    engine
        .check_send_trust(id, &ctx)
        .await
        .map_err(error_info)?;
    Ok(ctx)
}

async fn finish_send<R: Runtime>(
    app: AppHandle<R>,
    engine: Arc<Engine>,
    tab_id: String,
    id: Id,
    ctx: SendContext,
    cancel: CancellationToken,
    number: u64,
) {
    let outcome = match engine.send_for_tab(&tab_id, id, ctx, cancel).await {
        Ok(Some(view)) => ResponseEvent::Completed(view),
        Ok(None) => ResponseEvent::Cancelled,
        Err(e) => ResponseEvent::Failed(error_info(e)),
    };
    let view = match &outcome {
        ResponseEvent::Completed(view) => Some(view),
        _ => None,
    };
    let owner = app.state::<AppState>().end_send(&tab_id, number, view);
    if let Some(owner) = owner {
        let _ = emit_to(&app, &owner, &format!("response://{tab_id}"), outcome);
    }
}

/// Collection/folder headers request `id` inherits.
#[tauri::command]
#[specta::specta]
pub async fn request_inherited_headers<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<Vec<InheritedHeader>, ErrorInfo> {
    engine(&window)?
        .inherited_headers(id)
        .await
        .map_err(error_info)
}

/// The auth request `id` inherits from its folders and collection.
#[tauri::command]
#[specta::specta]
pub async fn request_inherited_auth<R: Runtime>(
    window: WebviewWindow<R>,
    id: Id,
) -> Result<InheritedAuth, ErrorInfo> {
    engine(&window)?
        .inherited_auth(id)
        .await
        .map_err(error_info)
}

/// Cancels the send running in the tab; `false` when none is.
#[tauri::command]
#[specta::specta]
pub async fn request_cancel<R: Runtime>(
    window: WebviewWindow<R>,
    tab_id: String,
) -> Result<bool, ErrorInfo> {
    check_tab(&tab_id)?;
    window
        .state::<AppState>()
        .cancel_send(window.label(), &tab_id)
}
