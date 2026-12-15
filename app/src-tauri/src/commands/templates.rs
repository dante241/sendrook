//! Request templates and snippets of the calling window's workspace (`templates/`).
//! Their changes reach the windows of that workspace as `templates://changed`.

use sendrook_model::{
    ErrorInfo, Id, ParentRef, RequestDraft, SnippetDef, TemplateContent, TemplateInfo,
    TemplateList, TemplateSaved, WorkspaceTree,
};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::engine;

#[tauri::command]
#[specta::specta]
pub async fn template_list<R: Runtime>(
    window: WebviewWindow<R>,
) -> Result<TemplateList, ErrorInfo> {
    engine(&window)?.templates().await.map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn template_read<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<TemplateContent, ErrorInfo> {
    engine(&window)?
        .template_read(&path)
        .await
        .map_err(error_info)
}

/// Saves the current draft of `request_id`, without its credentials, as template `name`.
#[tauri::command]
#[specta::specta]
pub async fn template_save_request<R: Runtime>(
    window: WebviewWindow<R>,
    request_id: Id,
    name: String,
    replace: bool,
) -> Result<TemplateSaved, ErrorInfo> {
    engine(&window)?
        .template_save_from_request(request_id, &name, replace)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn template_save_snippet<R: Runtime>(
    window: WebviewWindow<R>,
    name: String,
    snippet: SnippetDef,
    replace: bool,
) -> Result<TemplateSaved, ErrorInfo> {
    engine(&window)?
        .snippet_save(&name, snippet, replace)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn template_rename<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    name: String,
) -> Result<TemplateInfo, ErrorInfo> {
    engine(&window)?
        .template_rename(&path, &name)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn template_delete<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .template_delete(&path)
        .await
        .map_err(error_info)
}

/// Creates a request under `parent` from the request template at `path`, named `name`
/// (the template's name when `None`).
#[tauri::command]
#[specta::specta]
pub async fn template_instantiate<R: Runtime>(
    window: WebviewWindow<R>,
    path: String,
    parent: ParentRef,
    name: Option<String>,
    index: Option<usize>,
) -> Result<(Id, WorkspaceTree), ErrorInfo> {
    engine(&window)?
        .create_request_from_template(parent, &path, name.as_deref(), index)
        .await
        .map_err(error_info)
}

/// Merges the headers of the snippet at `path` into the draft of `request_id`.
#[tauri::command]
#[specta::specta]
pub async fn template_insert_snippet<R: Runtime>(
    window: WebviewWindow<R>,
    request_id: Id,
    path: String,
) -> Result<RequestDraft, ErrorInfo> {
    engine(&window)?
        .insert_snippet(request_id, &path)
        .await
        .map_err(error_info)
}
