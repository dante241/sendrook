//! Sendrook desktop app: thin Tauri adapter over `sendrook-engine`.

pub mod appearance;
mod commands;
pub mod menu;
mod startup;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::{ErrorInfo, ResponseEvent, UserSettings, WorkspaceEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::broadcast::error::RecvError;

/// State shared by every command.
pub struct AppState {
    pub engine: Arc<Engine>,
    /// Cancellation of the send running in each response tab.
    pub inflight: Mutex<HashMap<String, CancellationToken>>,
    /// `<data_dir>/settings.json`.
    pub settings_path: PathBuf,
    /// Why `settings.json` could not be loaded at startup (defaults are used then),
    /// until a `settings_set` replaces the file. Its lock also serializes every write of
    /// the user settings.
    pub settings_error: Mutex<Option<ErrorInfo>>,
}

impl AppState {
    pub(crate) fn inflight(&self) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.inflight.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Held while the user settings are read, changed and written.
    pub(crate) fn settings_write(&self) -> MutexGuard<'_, Option<ErrorInfo>> {
        self.settings_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn data_dir(&self) -> &Path {
        self.settings_path.parent().unwrap_or(&self.settings_path)
    }
}

pub(crate) fn error_info(e: EngineError) -> ErrorInfo {
    ErrorInfo {
        code: e.code().to_owned(),
        message: e.to_string(),
        detail: e.args(),
    }
}

/// Failures outside the engine (Tauri, OS) surface as `engine.internal`.
pub(crate) fn internal(e: impl std::fmt::Display) -> ErrorInfo {
    error_info(EngineError::Internal(e.to_string()))
}

/// Shows `settings` in the native shell: the window theme, and the menu when `relabel`.
pub(crate) fn apply_shell<R: Runtime>(
    app: &AppHandle<R>,
    settings: &UserSettings,
    relabel: bool,
) -> tauri::Result<()> {
    appearance::apply_native_theme(app, &settings.theme);
    if relabel {
        menu::apply(app, settings)?;
    }
    Ok(())
}

/// A tab id names the response store entry and the `response://<tab_id>` event.
pub(crate) fn check_tab(tab: &str) -> Result<(), ErrorInfo> {
    let valid = !tab.is_empty()
        && tab
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if valid {
        Ok(())
    } else {
        Err(error_info(EngineError::InvalidTab {
            tab: tab.to_owned(),
        }))
    }
}

/// Command list and IPC types; the TypeScript bindings are generated from it.
pub fn specta_builder<R: Runtime>() -> tauri_specta::Builder<R> {
    use commands::{app, item, request, response, settings, workspace};
    tauri_specta::Builder::new()
        .commands(tauri_specta::collect_commands![
            workspace::workspace_open,
            workspace::workspace_create,
            workspace::workspace_tree,
            workspace::workspace_recent,
            workspace::workspace_local_get,
            workspace::workspace_local_set,
            workspace::workspace_dirty,
            workspace::workspace_relative_path,
            workspace::workspace_file_size,
            item::item_create,
            item::item_rename,
            item::item_delete,
            item::item_restore,
            item::item_duplicate,
            item::item_move,
            item::item_path,
            item::item_reveal,
            settings::settings_explain,
            settings::settings_set_level,
            request::request_get,
            request::request_edit,
            request::request_save,
            request::request_discard,
            request::request_resolve_conflict,
            request::request_auto_headers,
            request::request_bulk_to_text,
            request::request_bulk_from_text,
            request::request_format_body,
            request::request_import_curl,
            request::request_export_curl,
            request::request_send::<tauri::Wry>,
            request::request_cancel,
            response::response_text,
            response::response_bytes,
            response::response_search,
            response::response_save,
            response::response_close,
            settings::settings_get,
            settings::settings_set::<tauri::Wry>,
            app::app_info::<tauri::Wry>,
            app::app_reveal_data_dir,
        ])
        .typ::<ErrorInfo>()
        .typ::<appearance::Appearance>()
        .typ::<ResponseEvent>()
        .typ::<WorkspaceEvent>()
        .dangerously_cast_bigints_to_number()
}

/// Registers every command, the [`AppState`] (settings at `<data_dir>/settings.json`)
/// and the forwarding of engine events to `workspace://changed`, all in place once the
/// app is built; the menu, the native window theme and the system colors watch start at
/// setup (they need the main thread). A failure to start the engine fails the app's setup.
pub fn build_app<R: Runtime>(builder: tauri::Builder<R>, data_dir: PathBuf) -> tauri::Builder<R> {
    let state = match app_state(&data_dir) {
        Ok(state) => state,
        Err(e) => return builder.setup(move |_| Err(e.into())),
    };
    let engine = Arc::clone(&state.engine);
    let events = tauri::plugin::Builder::<R>::new("workspace-events")
        .setup(move |app, _| {
            forward_workspace_events(app.clone(), &engine);
            Ok(())
        })
        .build();
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(events)
        .manage(state)
        .manage(appearance::SystemAppearance::default())
        .invoke_handler(specta_builder::<R>().invoke_handler())
        .on_page_load(|webview, payload| {
            // Safety net: the UI shows the hidden window; a broken UI must never leave the app invisible.
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                let window = webview.window();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    if window.is_visible().is_ok_and(|visible| !visible) {
                        let _ = window.show();
                    }
                });
            }
        })
        .setup(|app| {
            let settings = app.state::<AppState>().engine.user_settings();
            apply_shell(app.handle(), &settings, true)?;
            appearance::watch(app.handle());
            Ok(())
        })
}

fn app_state(data_dir: &Path) -> anyhow::Result<AppState> {
    std::fs::create_dir_all(data_dir)?;
    let settings_path = data_dir.join("settings.json");
    startup::mark_started();
    let engine = Engine::new()?;
    let (settings, settings_error) = startup::load_settings(&settings_path);
    engine.set_user_settings(settings);
    Ok(AppState {
        engine: Arc::new(engine),
        inflight: Mutex::default(),
        settings_path,
        settings_error: Mutex::new(settings_error),
    })
}

fn forward_workspace_events<R: Runtime>(app: AppHandle<R>, engine: &Engine) {
    let mut events = engine.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    let _ = app.emit("workspace://changed", event);
                }
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });
}

/// Starts the desktop app with its single main window (declared in `tauri.conf.json`).
pub fn run() -> anyhow::Result<()> {
    startup::mark_started();
    let context = tauri::generate_context!();
    let data_dir = app_data_dir(&context.config().identifier)?;
    build_app(tauri::Builder::default(), data_dir).run(context)?;
    Ok(())
}

/// Tauri's `app_data_dir`, resolved before the app exists because [`build_app`] needs it:
/// the platform data directory joined with the bundle identifier.
fn app_data_dir(identifier: &str) -> anyhow::Result<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::home_dir().map(|h| h.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::home_dir().map(|h| h.join(".local/share")))
    };
    let base = base.ok_or_else(|| anyhow::anyhow!("cannot locate the user data directory"))?;
    Ok(base.join(identifier))
}
