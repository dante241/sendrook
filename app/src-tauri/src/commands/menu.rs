use sendrook_model::{ErrorInfo, MenuBinding};
use tauri::{AppHandle, Runtime};

use crate::internal;

/// Sets the accelerators of the menu items (`bindings` replaces the previous list; a
/// command left out or without an accelerator shows none).
#[tauri::command]
#[specta::specta]
pub async fn menu_set_bindings<R: Runtime>(
    app: AppHandle<R>,
    bindings: Vec<MenuBinding>,
) -> Result<(), ErrorInfo> {
    crate::menu::set_bindings(&app, bindings).map_err(internal)
}
