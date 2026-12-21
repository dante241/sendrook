//! Sendrook desktop app: thin Tauri adapter over `sendrook-engine`.

pub mod appearance;
mod commands;
mod mcp_asks;
pub mod menu;
pub mod monitors;
mod startup;
pub mod update;
pub mod windows;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sendrook_ai::{AiLimits, AiService};
use sendrook_engine::i18n::Translator;
use sendrook_engine::{
    Engine, EngineError, EngineShared, OsTrash, SharedOptions, TrashBin, WorkspaceRegistry,
};
use sendrook_mcp_server::{
    Activity, McpServer, McpServerEvent, PERMISSION_TIMEOUT, Toolbox, Tools,
};
use sendrook_model::{
    AiEvent, ApiDesignOpen, ConsoleChanged, ErrorInfo, HistoryChanged, LoadProgress, LoadTestOpen,
    McpAsk, McpAskClosed, MockDef, MockEvent, MonitorFailed, MonitorRan, PromptField,
    ResponseEvent, RunProgress, SessionEvent, SettingsSnapshot, SpecChanged, TabDetached,
    TemplatesChanged, ThemeCatalog, UntrustedScripts, UserSettings, WorkspaceEvent,
};
use sendrook_monitor::MonitorEngine;
use sendrook_platform::protocols;
use sendrook_platform::secrets::PlatformSecretStores;
use sendrook_platform::shell::ShellPath;
use sendrook_platform::{SecretStore, SecretStores};
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

/// Where the app keeps its files, the jq worker executable (`None` = this exe), the
/// secret stores its engines read and write, and how the MCP server runs.
pub struct AppOptions {
    pub data_dir: PathBuf,
    pub transform_worker: Option<PathBuf>,
    pub secret_stores: Arc<dyn SecretStores>,
    pub mcp: McpAppOptions,
}

/// The MCP server of the app: the machine store of its access token, a port replacing
/// the settings port (`None` = the settings port), and how long a send waits for the
/// user's answer.
pub struct McpAppOptions {
    pub secrets: Arc<dyn SecretStore>,
    pub port_override: Option<u16>,
    pub ask_timeout: Duration,
}

impl McpAppOptions {
    /// The settings port and the default answer wait.
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            secrets,
            port_override: None,
            ask_timeout: PERMISSION_TIMEOUT,
        }
    }
}

/// State shared by every command.
pub struct AppState {
    /// One engine per open workspace root, all over the same [`EngineShared`].
    pub registry: Arc<WorkspaceRegistry>,
    /// Engine without a workspace: user settings, the console, and windows that have
    /// not opened a workspace yet.
    pub idle: Arc<Engine>,
    /// `<default data folder>/settings.json`.
    pub settings_path: PathBuf,
    /// The data folder in effect: the `data_dir` setting when usable, else the default.
    data_dir: PathBuf,
    pub(crate) windows: windows::Windows,
    /// Runs the saved monitors of every workspace on their schedule.
    pub monitors: monitors::Scheduler,
    /// The assistant stream of each window.
    pub(crate) ai_streams: commands::ai::AiStreams,
    /// The assistant; always `Some` while the app runs.
    pub ai: Option<Arc<AiService>>,
    /// The tools of the MCP server, callable in process even while its listener is off.
    pub mcp_tools: Arc<dyn Tools>,
    /// The local MCP server, serving [`AppState::mcp_tools`].
    pub mcp_server: Arc<McpServer>,
    /// The permission questions of the MCP server tools.
    pub(crate) mcp_asks: Arc<mcp_asks::AppAsker>,
    /// The port replacing the settings port of the MCP server.
    pub(crate) mcp_port_override: Option<u16>,
}

impl AppState {
    pub(crate) fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}

pub(crate) fn error_info(e: EngineError) -> ErrorInfo {
    let detail = e.args();
    // The engine's sentence counts only scripts; the Fluent one names local commands too.
    let message = match e {
        EngineError::TrustRequired { .. } => Translator::new("en").error(e.code(), &detail),
        _ => e.to_string(),
    };
    ErrorInfo {
        code: e.code().to_owned(),
        message,
        detail,
    }
}

/// Payload of `cookies://changed`: the jar of the window's workspace changed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct CookiesChanged {
    pub revision: u64,
}

/// Payload of `auth://<flow_id>`: `status` is `pending`, `slow_down`, `done` or `error`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct OAuth2Progress {
    pub flow_id: String,
    pub status: String,
}

/// Payload of `workspaces://select`: the workspaces window, already open, selects `path`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct WorkspacesSelect {
    pub path: String,
}

/// Payload of `settings://section`: the settings window, already open, shows `section`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SettingsSection {
    pub section: String,
}

/// Payload of `extensions://select`: the Extensions window, already open, shows `item`
/// (`themes`, `templates`, `theme:<id>`, `template:<path>`; `None` keeps its selection)
/// of the workspace it is now bound to (`None` without one).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ExtensionsSelect {
    pub item: Option<String>,
    pub workspace: Option<String>,
}

/// Failures outside the engine (Tauri, OS) surface as `engine.internal`.
pub(crate) fn internal(e: impl std::fmt::Display) -> ErrorInfo {
    error_info(EngineError::Internal(e.to_string()))
}

/// Shows `settings` in the native shell: the window theme (the mode in effect with the
/// theme in use), and the menu when `relabel`.
pub(crate) fn apply_shell<R: Runtime>(
    app: &AppHandle<R>,
    settings: &UserSettings,
    relabel: bool,
) -> tauri::Result<()> {
    appearance::apply_native_theme(app, &app.state::<AppState>().idle.effective_mode());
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
    use commands::{
        ai, app, auth, collection, console, cookie, env, example, git, grpc, history, import, item,
        load, mcp, mcp_server, menu, mock, monitor, plugins, request, response, run, secret,
        session, settings, soap, spec, templates, themes, trust, update, window, workspace,
        workspaces,
    };
    tauri_specta::Builder::new()
        .commands(tauri_specta::collect_commands![
            workspace::workspace_open::<tauri::Wry>,
            workspace::workspace_create::<tauri::Wry>,
            workspace::git_available,
            workspace::workspace_tree::<tauri::Wry>,
            workspace::workspace_recent,
            workspace::workspace_reveal::<tauri::Wry>,
            workspace::workspace_local_get::<tauri::Wry>,
            workspace::workspace_local_set::<tauri::Wry>,
            workspace::workspace_dirty::<tauri::Wry>,
            workspace::workspace_relative_path::<tauri::Wry>,
            workspace::workspace_file_size::<tauri::Wry>,
            item::item_create::<tauri::Wry>,
            item::item_rename::<tauri::Wry>,
            item::item_delete::<tauri::Wry>,
            item::item_restore::<tauri::Wry>,
            item::item_duplicate::<tauri::Wry>,
            item::item_move::<tauri::Wry>,
            item::item_path::<tauri::Wry>,
            item::item_reveal::<tauri::Wry>,
            settings::settings_explain::<tauri::Wry>,
            settings::settings_set_level::<tauri::Wry>,
            request::request_get::<tauri::Wry>,
            request::request_edit::<tauri::Wry>,
            request::request_save::<tauri::Wry>,
            request::request_discard::<tauri::Wry>,
            request::request_resolve_conflict::<tauri::Wry>,
            request::request_conflict_versions::<tauri::Wry>,
            request::request_auto_headers::<tauri::Wry>,
            request::request_bulk_to_text,
            request::request_bulk_from_text,
            request::request_format_body::<tauri::Wry>,
            request::request_import_curl::<tauri::Wry>,
            request::request_export_snippet::<tauri::Wry>,
            request::request_send::<tauri::Wry>,
            request::request_cancel::<tauri::Wry>,
            response::response_text::<tauri::Wry>,
            response::response_bytes::<tauri::Wry>,
            response::response_search::<tauri::Wry>,
            response::response_save::<tauri::Wry>,
            response::response_close::<tauri::Wry>,
            settings::settings_get,
            settings::settings_set::<tauri::Wry>,
            app::app_info::<tauri::Wry>,
            app::app_reveal_data_dir,
            window::window_open::<tauri::Wry>,
            window::window_bootstrap::<tauri::Wry>,
            window::window_detach::<tauri::Wry>,
            window::window_ready::<tauri::Wry>,
            window::window_close::<tauri::Wry>,
            window::window_open_settings::<tauri::Wry>,
            response::response_filter::<tauri::Wry>,
            response::response_filter_text::<tauri::Wry>,
            response::response_diff::<tauri::Wry>,
            response::response_diff_page::<tauri::Wry>,
            response::response_document_close::<tauri::Wry>,
            response::response_transform_cancel::<tauri::Wry>,
            example::example_save::<tauri::Wry>,
            example::example_list::<tauri::Wry>,
            example::example_rename::<tauri::Wry>,
            example::example_delete::<tauri::Wry>,
            example::example_restore::<tauri::Wry>,
            example::example_open::<tauri::Wry>,
            item::item_description::<tauri::Wry>,
            item::item_set_description::<tauri::Wry>,
            collection::collection_docs::<tauri::Wry>,
            console::console_list,
            console::console_get,
            console::console_clear,
            console::console_copy,
            app::app_open_link,
            env::env_list::<tauri::Wry>,
            env::env_select::<tauri::Wry>,
            env::env_create::<tauri::Wry>,
            env::env_save::<tauri::Wry>,
            env::env_delete::<tauri::Wry>,
            env::env_restore::<tauri::Wry>,
            env::env_duplicate::<tauri::Wry>,
            env::env_usage::<tauri::Wry>,
            env::env_set_local::<tauri::Wry>,
            env::env_sources::<tauri::Wry>,
            env::env_yaml::<tauri::Wry>,
            cookie::cookies_import::<tauri::Wry>,
            cookie::cookies_export::<tauri::Wry>,
            workspaces::workspaces_set_file_change,
            workspaces::workspaces_set_reload,
            env::globals_set::<tauri::Wry>,
            item::item_config_get::<tauri::Wry>,
            item::item_config_set::<tauri::Wry>,
            env::vars_context::<tauri::Wry>,
            request::request_inherited_headers::<tauri::Wry>,
            secret::secret_set::<tauri::Wry>,
            secret::secret_reveal::<tauri::Wry>,
            secret::secret_unlock::<tauri::Wry>,
            secret::secret_extract::<tauri::Wry>,
            auth::auth_oauth2_authorize::<tauri::Wry>,
            auth::auth_oauth2_wait::<tauri::Wry>,
            auth::auth_oauth2_cancel::<tauri::Wry>,
            auth::auth_oauth2_token_get::<tauri::Wry>,
            auth::auth_oauth2_token_clear::<tauri::Wry>,
            request::request_inherited_auth::<tauri::Wry>,
            cookie::cookie_list::<tauri::Wry>,
            cookie::cookie_set::<tauri::Wry>,
            cookie::cookie_delete::<tauri::Wry>,
            cookie::cookie_clear::<tauri::Wry>,
            import::import_preview_paths::<tauri::Wry>,
            import::import_preview_text::<tauri::Wry>,
            import::import_commit::<tauri::Wry>,
            collection::collection_export::<tauri::Wry>,
            menu::menu_set_bindings::<tauri::Wry>,
            workspaces::workspaces_list,
            workspaces::workspaces_info,
            workspaces::workspaces_rename,
            workspaces::workspaces_move,
            workspaces::workspaces_set_default_env,
            workspaces::workspaces_set_defaults,
            workspaces::workspaces_forget,
            workspaces::workspaces_relocate,
            workspaces::workspaces_trash,
            workspaces::workspaces_reveal,
            workspaces::workspaces_open::<tauri::Wry>,
            window::window_open_workspaces::<tauri::Wry>,
            history::history_list::<tauri::Wry>,
            history::history_get::<tauri::Wry>,
            history::history_view::<tauri::Wry>,
            history::history_open::<tauri::Wry>,
            history::history_save::<tauri::Wry>,
            history::history_delete::<tauri::Wry>,
            history::history_clear::<tauri::Wry>,
            history::request_save_as::<tauri::Wry>,
            app::app_data_dir_set,
            app::app_data_dir_notice,
            app::app_restart::<tauri::Wry>,
            window::window_run_command::<tauri::Wry>,
            window::window_has_main::<tauri::Wry>,
            workspaces::workspaces_history_clear,
            trust::workspace_trust_get::<tauri::Wry>,
            trust::workspace_trust_set::<tauri::Wry>,
            trust::workspace_trust_roots,
            item::item_scripts_set::<tauri::Wry>,
            window::window_open_runner::<tauri::Wry>,
            window::window_reveal_request::<tauri::Wry>,
            run::run_plan::<tauri::Wry>,
            run::run_data_load,
            run::run_start::<tauri::Wry>,
            run::run_cancel::<tauri::Wry>,
            run::run_report_name::<tauri::Wry>,
            run::run_export::<tauri::Wry>,
            load::load_check::<tauri::Wry>,
            load::load_start::<tauri::Wry>,
            load::load_cancel::<tauri::Wry>,
            load::load_report_name::<tauri::Wry>,
            load::load_export::<tauri::Wry>,
            load::load_report_list::<tauri::Wry>,
            load::load_report_open::<tauri::Wry>,
            load::load_test_list::<tauri::Wry>,
            load::load_test_save::<tauri::Wry>,
            load::load_test_delete::<tauri::Wry>,
            monitor::monitor_list::<tauri::Wry>,
            monitor::monitor_save::<tauri::Wry>,
            monitor::monitor_delete::<tauri::Wry>,
            monitor::monitor_mute::<tauri::Wry>,
            monitor::monitor_show_run::<tauri::Wry>,
            monitor::run_history_list::<tauri::Wry>,
            monitor::run_history_get::<tauri::Wry>,
            window::window_open_load_test::<tauri::Wry>,
            request::graphql_schema::<tauri::Wry>,
            session::session_open::<tauri::Wry>,
            session::session_send::<tauri::Wry>,
            session::session_emit::<tauri::Wry>,
            session::session_close::<tauri::Wry>,
            session::session_message::<tauri::Wry>,
            session::session_clear::<tauri::Wry>,
            session::session_end::<tauri::Wry>,
            grpc::grpc_services::<tauri::Wry>,
            grpc::grpc_skeleton::<tauri::Wry>,
            mcp::mcp_list::<tauri::Wry>,
            mcp::mcp_call::<tauri::Wry>,
            session::session_publish::<tauri::Wry>,
            session::session_subscribe::<tauri::Wry>,
            session::session_unsubscribe::<tauri::Wry>,
            soap::soap_operations::<tauri::Wry>,
            soap::soap_envelope::<tauri::Wry>,
            spec::spec_list::<tauri::Wry>,
            spec::spec_read::<tauri::Wry>,
            spec::spec_save::<tauri::Wry>,
            spec::spec_create::<tauri::Wry>,
            spec::spec_rename::<tauri::Wry>,
            spec::spec_delete::<tauri::Wry>,
            spec::spec_lint::<tauri::Wry>,
            spec::spec_doc::<tauri::Wry>,
            spec::spec_sync_preview::<tauri::Wry>,
            spec::spec_sync_commit::<tauri::Wry>,
            spec::spec_sync_undo::<tauri::Wry>,
            mock::mock_start::<tauri::Wry>,
            mock::mock_stop::<tauri::Wry>,
            mock::mock_list::<tauri::Wry>,
            mock::mock_traffic::<tauri::Wry>,
            mock::mock_update::<tauri::Wry>,
            mock::mock_server_list::<tauri::Wry>,
            mock::mock_server_create::<tauri::Wry>,
            mock::mock_server_delete::<tauri::Wry>,
            window::window_open_api_design::<tauri::Wry>,
            git::git_status::<tauri::Wry>,
            git::git_init::<tauri::Wry>,
            git::git_branches::<tauri::Wry>,
            git::git_log::<tauri::Wry>,
            git::git_diff::<tauri::Wry>,
            git::git_stage::<tauri::Wry>,
            git::git_unstage::<tauri::Wry>,
            git::git_commit::<tauri::Wry>,
            git::git_switch::<tauri::Wry>,
            git::git_sync::<tauri::Wry>,
            git::git_cancel::<tauri::Wry>,
            git::git_conflict::<tauri::Wry>,
            git::git_resolve::<tauri::Wry>,
            git::git_merge_abort::<tauri::Wry>,
            window::window_open_git::<tauri::Wry>,
            themes::theme_list::<tauri::Wry>,
            themes::theme_preview::<tauri::Wry>,
            themes::theme_install::<tauri::Wry>,
            themes::theme_remove::<tauri::Wry>,
            themes::theme_export::<tauri::Wry>,
            templates::template_list::<tauri::Wry>,
            templates::template_read::<tauri::Wry>,
            templates::template_save_request::<tauri::Wry>,
            templates::template_save_snippet::<tauri::Wry>,
            templates::template_rename::<tauri::Wry>,
            templates::template_delete::<tauri::Wry>,
            templates::template_instantiate::<tauri::Wry>,
            templates::template_insert_snippet::<tauri::Wry>,
            window::window_open_extensions::<tauri::Wry>,
            plugins::plugin_list::<tauri::Wry>,
            plugins::plugin_preview::<tauri::Wry>,
            plugins::plugin_install::<tauri::Wry>,
            plugins::plugin_approve::<tauri::Wry>,
            plugins::plugin_set_enabled::<tauri::Wry>,
            plugins::plugin_set_grants::<tauri::Wry>,
            plugins::plugin_remove::<tauri::Wry>,
            ai::ai_prepare::<tauri::Wry>,
            ai::ai_send::<tauri::Wry>,
            ai::ai_cancel::<tauri::Wry>,
            ai::ai_key_state::<tauri::Wry>,
            ai::ai_open_request::<tauri::Wry>,
            ai::ai_models::<tauri::Wry>,
            ai::ai_test_connection::<tauri::Wry>,
            ai::ai_continue::<tauri::Wry>,
            ai::ai_conversation_end::<tauri::Wry>,
            mcp_server::mcp_server_status,
            mcp_server::mcp_server_activity,
            mcp_server::mcp_server_answer::<tauri::Wry>,
            mcp_server::mcp_server_token,
            mcp_server::mcp_server_token_reset,
            update::update_check::<tauri::Wry>,
            update::update_install::<tauri::Wry>,
            update::update_pending::<tauri::Wry>,
        ])
        .typ::<ErrorInfo>()
        .typ::<appearance::Appearance>()
        .typ::<ResponseEvent>()
        .typ::<WorkspaceEvent>()
        .typ::<SettingsSnapshot>()
        .typ::<ConsoleChanged>()
        .typ::<TabDetached>()
        .typ::<PromptField>()
        .typ::<CookiesChanged>()
        .typ::<OAuth2Progress>()
        .typ::<WorkspacesSelect>()
        .typ::<SettingsSection>()
        .typ::<crate::menu::MenuCommand>()
        .typ::<HistoryChanged>()
        // The send policy for scripts of a workspace not trusted (`SendContext`).
        .typ::<UntrustedScripts>()
        .typ::<RunProgress>()
        // Payloads of `load://<run_id>`, `loadtest://open`, `monitor://failed`, `monitor://ran`.
        .typ::<LoadProgress>()
        .typ::<LoadTestOpen>()
        .typ::<MonitorFailed>()
        .typ::<MonitorRan>()
        // Payload of `session://<tab_id>`.
        .typ::<SessionEvent>()
        // Payloads of `spec://changed` and `apidesign://open`.
        .typ::<SpecChanged>()
        .typ::<ApiDesignOpen>()
        // Mock types no command or event of the app carries.
        .typ::<MockDef>()
        .typ::<MockEvent>()
        // Payloads of `themes://changed`, `templates://changed` and `extensions://select`.
        .typ::<ThemeCatalog>()
        .typ::<TemplatesChanged>()
        .typ::<ExtensionsSelect>()
        // Payload of `ai://<stream_id>`.
        .typ::<AiEvent>()
        // Payloads of `mcp-server://ask` and `mcp-server://ask-closed`.
        .typ::<McpAsk>()
        .typ::<McpAskClosed>()
        // Payload of `update://available`.
        .typ::<crate::update::UpdateInfo>()
        .dangerously_cast_bigints_to_number()
}

/// Registers every command, the [`AppState`] (settings at `<data_dir>/settings.json`),
/// the window event handling and the forwarding of console changes to
/// `console://changed`, all in place once the app is built (workspace events are
/// forwarded per engine as windows bind to it); the menu, the native window theme and
/// the system colors watch start at setup (they need the main thread). A failure to
/// start the engine fails the app's setup.
pub fn build_app<R: Runtime>(builder: tauri::Builder<R>, options: AppOptions) -> tauri::Builder<R> {
    build_app_with(builder, options, None, ShellPath::new())
}

/// [`build_app`] whose engines put the files their saves drop into `trash`.
fn build_app_with<R: Runtime>(
    builder: tauri::Builder<R>,
    options: AppOptions,
    trash: Option<Arc<dyn TrashBin>>,
    shell: Arc<ShellPath>,
) -> tauri::Builder<R> {
    let state = match app_state(options, trash, shell) {
        Ok(state) => state,
        Err(e) => return builder.setup(move |_| Err(e.into())),
    };
    let engine = Arc::clone(&state.idle);
    let events = tauri::plugin::Builder::<R>::new("workspace-events")
        .setup(move |app, _| {
            forward(app.clone(), engine.subscribe_console(), "console://changed");
            let history = engine.shared().subscribe_history();
            forward(app.clone(), history, "history://changed");
            start_mcp_server(app);
            Ok(())
        })
        .build();
    // Every webview, the config's `main` included, stays on the app's own pages.
    let guard = tauri::plugin::Builder::<R>::new("navigation-guard")
        .on_navigation(|webview, url| {
            let dev_url = webview.config().build.dev_url.as_ref();
            windows::navigation_allowed(url, dev_url.filter(|_| tauri::is_dev()))
        })
        .build();
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(update::OptionalUpdater::new())
        .plugin(events)
        .plugin(guard)
        .manage(state)
        .manage(appearance::SystemAppearance::default())
        .manage(menu::MenuBindings::default())
        .manage(update::Pending::default())
        .invoke_handler(specta_builder::<R>().invoke_handler())
        .on_menu_event(|app, event| menu::on_menu_event(app, event.id().as_ref()))
        .on_window_event(windows::on_window_event)
        .on_page_load(|webview, payload| {
            // A loading page has no UI to ask about a close until it boots again.
            if payload.event() == tauri::webview::PageLoadEvent::Started {
                webview.state::<AppState>().page_loading(webview.label());
            }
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
            let settings = app.state::<AppState>().idle.user_settings();
            apply_shell(app.handle(), &settings, true)?;
            appearance::watch(app.handle());
            monitors::start(app.handle());
            Ok(())
        })
}

/// Lets the MCP server ask the app's windows, passes its events on to every window as
/// `mcp-server://status` and `mcp-server://activity`, and starts its listener when the
/// user settings enable it.
fn start_mcp_server<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let settings = state.idle.user_settings();
    state.mcp_asks.attach(app.clone());
    let mut events = state.mcp_server.subscribe();
    let to = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let _ = match events.recv().await {
                Ok(McpServerEvent::Status(s)) => windows::emit(&to, "mcp-server://status", s),
                Ok(McpServerEvent::Activity(a)) => windows::emit(&to, "mcp-server://activity", a),
                Err(RecvError::Lagged(_)) => Ok(()),
                Err(RecvError::Closed) => break,
            };
        }
    });
    let apply = state
        .mcp_server
        .apply(&settings.mcp_server, state.mcp_port_override);
    tauri::async_runtime::block_on(apply);
}

fn app_state(
    options: AppOptions,
    trash: Option<Arc<dyn TrashBin>>,
    shell: Arc<ShellPath>,
) -> anyhow::Result<AppState> {
    std::fs::create_dir_all(&options.data_dir)?;
    let settings_path = options.data_dir.join("settings.json");
    startup::mark_started();
    let shared = EngineShared::new(SharedOptions {
        settings_path: Some(settings_path.clone()),
        transform_worker: options.transform_worker,
        data_dir: Some(options.data_dir.clone()),
        command_path_fn: Some(Arc::new(move || shell.get())),
        protocols: protocols::registry(),
        ..SharedOptions::new(options.secret_stores)
    })?;
    let data_dir = shared.data_dir().unwrap_or(options.data_dir);
    let registry = Arc::new(WorkspaceRegistry::new(Arc::clone(&shared)));
    let idle = Arc::new(match trash {
        Some(bin) => Engine::with_shared(shared).with_trash(bin),
        None => Engine::with_shared(shared),
    });
    let workspaces = Arc::new(mcp_asks::AppWorkspaces {
        registry: Arc::clone(&registry),
        idle: Arc::clone(&idle),
    });
    let asks = Arc::new(mcp_asks::AppAsker::new(options.mcp.ask_timeout));
    let activity = Arc::new(Activity::new());
    let mcp_tools: Arc<dyn Tools> = Arc::new(Toolbox::new(
        workspaces,
        Arc::clone(&asks) as _,
        Arc::clone(&activity),
    ));
    let mcp_server = McpServer::new(Arc::clone(&mcp_tools), options.mcp.secrets, activity);
    let state = AppState {
        registry,
        idle,
        settings_path,
        data_dir,
        windows: windows::Windows::default(),
        monitors: monitors::Scheduler::default(),
        ai_streams: commands::ai::AiStreams::default(),
        ai: Some(Arc::new(
            AiService::new(AiLimits::default()).with_tools(Arc::clone(&mcp_tools)),
        )),
        mcp_tools,
        mcp_server,
        mcp_asks: asks,
        mcp_port_override: options.mcp.port_override,
    };
    // The saved monitors are scheduled from the moment the app starts.
    let saved = state.idle.all_monitors();
    state.monitors.reload(saved, monitors::now_ms());
    Ok(state)
}

/// Emits every message of `events` to all windows as `name`.
fn forward<R: Runtime, T: serde::Serialize + Clone + Send + 'static>(
    app: AppHandle<R>,
    mut events: broadcast::Receiver<T>,
    name: &'static str,
) {
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    let _ = windows::emit(&app, name, event);
                }
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });
}

/// Starts the desktop app with its single main window (declared in `tauri.conf.json`);
/// deleted workspace files go to the OS Trash; the login shell's `PATH` is asked in the
/// background from the start; the daily update check runs once the app is built.
pub fn run() -> anyhow::Result<()> {
    startup::mark_started();
    let shell = ShellPath::new();
    shell.prefetch();
    let context = tauri::generate_context!();
    let data_dir = sendrook_engine::default_data_dir(&context.config().identifier)
        .ok_or_else(|| anyhow::anyhow!("cannot locate the user data directory"))?;
    let options = AppOptions {
        data_dir,
        transform_worker: None,
        secret_stores: Arc::new(PlatformSecretStores::new()),
        mcp: McpAppOptions::new(sendrook_platform::secrets::keychain()),
    };
    let trash: Arc<dyn TrashBin> = Arc::new(OsTrash::new());
    let app =
        build_app_with(tauri::Builder::default(), options, Some(trash), shell).build(context)?;
    update::check_on_launch(app.handle());
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            on_exit(app);
        }
    });
    Ok(())
}

/// Frees what an app holds that its process would otherwise keep until it exits (tauri
/// drops managed state only then): [`on_exit`], then the engine runtime, the proxy
/// watcher, the history database and every window's engine with its file watcher. For
/// a process that builds many apps (tests); the app is unusable afterwards. An app whose
/// state failed to build holds nothing to free.
pub fn release<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    on_exit(app);
    state.idle.shared().shut_down();
    state.windows.clear();
}

/// An app that is [`release`]d when dropped, for a process that builds many apps (tests).
pub struct ReleaseOnDrop<R: Runtime>(pub tauri::App<R>);

impl<R: Runtime> std::ops::Deref for ReleaseOnDrop<R> {
    type Target = tauri::App<R>;
    fn deref(&self) -> &tauri::App<R> {
        &self.0
    }
}

impl<R: Runtime> Drop for ReleaseOnDrop<R> {
    fn drop(&mut self) {
        release(self.0.handle());
    }
}

/// Cleanup of an app about to quit: the monitor loop stops, and since the process exits
/// without dropping its state, the spilled bodies of the responses still shown are
/// deleted here.
pub fn on_exit<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    state.monitors.stop();
    tauri::async_runtime::block_on(state.mcp_server.stop());
    state.idle.shared().remove_response_files();
}
