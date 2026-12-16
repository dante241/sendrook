use sendrook_model::{ErrorInfo, Id, RequestDraft, SecretScope, TemplateField};
use tauri::{Runtime, WebviewWindow};

use crate::error_info;
use crate::windows::{engine, workspace_engine};

#[tauri::command]
#[specta::specta]
pub async fn secret_set<R: Runtime>(
    window: WebviewWindow<R>,
    scope: SecretScope,
    key: String,
    value: String,
) -> Result<(), ErrorInfo> {
    workspace_engine(&window)?
        .secret_set(scope, key, value)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn secret_reveal<R: Runtime>(
    window: WebviewWindow<R>,
    scope: SecretScope,
    key: String,
) -> Result<Option<String>, ErrorInfo> {
    engine(&window)?
        .secret_reveal(scope, key)
        .await
        .map_err(error_info)
}

#[tauri::command]
#[specta::specta]
pub async fn secret_unlock<R: Runtime>(
    window: WebviewWindow<R>,
    passphrase: String,
) -> Result<(), ErrorInfo> {
    engine(&window)?
        .secret_unlock(passphrase)
        .await
        .map_err(error_info)
}

/// Moves `start..end` (UTF-16) of `field` into secret variable `name`; returns the draft.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn secret_extract<R: Runtime>(
    window: WebviewWindow<R>,
    request_id: Id,
    field: TemplateField,
    start: u32,
    end: u32,
    name: String,
    scope: SecretScope,
    expected_revision: u64,
) -> Result<RequestDraft, ErrorInfo> {
    // A short name keeps the call on one line (commands stay thin).
    let rev = expected_revision;
    engine(&window)?
        .secret_extract(request_id, field, start, end, name, scope, rev)
        .await
        .map_err(error_info)
}
