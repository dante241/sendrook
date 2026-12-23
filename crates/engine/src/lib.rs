//! Sendrook engine: the single request pipeline used by GUI and CLI.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub mod assertions;
mod auth;
pub mod chain;
pub mod chart;
mod config;
mod console;
pub mod console_redact;
mod cookies;
mod docs;
mod drafts;
mod error;
pub mod examples;
mod export;
mod export_collection;
mod git;
mod graphql;
mod grpc;
pub mod headers;
mod history;
pub mod history_mask;
mod import;
pub mod leaks;
mod mcp;
mod network;
mod oauth2;
mod ops;
mod paths;
pub mod plugins;
mod ports;
mod response;
pub mod run;
mod run_data;
mod scripts;
mod secrets;
mod send;
pub mod send_doc;
pub mod sensitive;
mod session;
mod sessions;
pub mod settings;
mod soap;
mod source;
mod spec;
mod spec_sync;
pub mod templates;
pub mod themes;
pub mod transform;
mod trust;
mod undo;
mod vars;
mod watch;
mod workspaces;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, PoisonError, RwLock, Weak};
use std::time::{Duration, SystemTime};

use sendrook_model::protocol_api::ProtocolRegistry;
use sendrook_model::{
    DataDirNotice, Diagnostic, Item, NetworkSettings, NodeKind, PendingDataDir, TreeNode,
    Workspace, WorkspaceEvent, WorkspaceSnapshot, WorkspaceTemplate, WorkspaceTree,
};
use sendrook_storage::{DataDirFs, SecretStores};
use sendrook_workspace::{FileIndex, Opened};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::{MappedMutexGuard, Mutex, MutexGuard, broadcast};

pub use error::{ERROR_CODES, EngineError, WARNING_CODES};
pub use graphql::{OperationType, operation_type};
pub use grpc::GrpcReply;
pub use history_mask::MaskedRequest;
pub use mcp::McpOnce;
pub use paths::{APP_IDENTIFIER, default_data_dir};
pub use ports::OwnWrites;
pub use response::ResponseSnapshot;
pub use run_data::load_run_data;
pub use send::{ExecutionResult, MaskedHeader, MaskedSend};
pub use sendrook_http::CookieJar;
pub use sendrook_i18n as i18n;
pub use sendrook_plugin::Limits as PluginLimits;
pub use sendrook_workspace::{OsTrash, TrashBin};
pub use session::SessionHandle;
pub use sessions::WorkspaceRegistry;
pub use tokio::sync::mpsc;
pub use tokio_util::sync::CancellationToken;
pub use vars::{DynamicSource, read_env_file};

/// Clock of auth signing and token expiry; injectable for deterministic tests.
pub type AuthClock = Arc<dyn Fn() -> SystemTime + Send + Sync>;
/// `n` random bytes for auth nonces and PKCE; injectable for deterministic tests.
pub type AuthEntropy = Arc<dyn Fn(usize) -> Vec<u8> + Send + Sync>;
/// Source of the `PATH` of MCP stdio commands, asked when a server starts; it may block
/// (the app waits for its login shell there), so the engine calls it off the async
/// workers. `None` = the process `PATH`.
pub type CommandPathFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Process-wide knobs of an [`EngineShared`].
#[derive(Clone)]
pub struct SharedOptions {
    /// User settings file; `None` keeps the settings in memory only.
    pub settings_path: Option<PathBuf>,
    /// Executable run with `--sendrook-transform-worker` for jq; `None` = the current exe.
    pub transform_worker: Option<PathBuf>,
    /// How long a filter or diff job may run.
    pub transform_deadline: Duration,
    /// Values of dynamic variables; `None` = uuid v4, `SystemTime` seconds and
    /// `fastrand` 0..=1000.
    pub dynamic_values: Option<DynamicSource>,
    /// Where secret values live, per workspace root.
    pub secret_store: Arc<dyn SecretStores>,
    /// Default app data directory (persistent cookies, `history.sqlite`); the
    /// `data_dir` user setting overrides it when usable. `None` = cookies in memory
    /// only and no history.
    pub data_dir: Option<PathBuf>,
    /// Hook called before each step of a data folder move; `None` = none (tests).
    pub data_dir_fs: Option<Arc<dyn DataDirFs>>,
    pub auth_clock: Option<AuthClock>,
    pub auth_entropy: Option<AuthEntropy>,
    /// Proxy routing; `Some` wins over the network settings (tests).
    pub proxy_resolver: Option<Arc<dyn sendrook_http::ProxyResolver>>,
    /// Network settings; `Some` wins over `UserSettings.network` (CLI).
    pub network: Option<NetworkSettings>,
    /// Wall time and heap of each script job.
    pub script_limits: sendrook_script::Limits,
    /// Environment values scripts set stay in memory for the life of the engine, like
    /// collection and global values: nothing goes to `.sendrook/local.yaml` or the
    /// secret store (CLI runs).
    pub script_writes_in_memory: bool,
    /// `PATH` that MCP stdio commands are looked up in; `None` = `command_path_fn`, else
    /// the process `PATH`.
    pub command_path: Option<String>,
    /// [`SharedOptions::command_path`] resolved on the first stdio spawn instead of up
    /// front (the app's login shell must not delay its start); used when
    /// `command_path` is `None`.
    pub command_path_fn: Option<CommandPathFn>,
    /// Git program of source control and New Workspace; `None` = `git` looked up in
    /// the `PATH` of child processes ([`SharedOptions::command_path`]).
    pub git_program: Option<PathBuf>,
    /// Environment added to every Git process (tests isolate config and identity).
    pub git_env: Vec<(String, String)>,
    /// Wall time (less the time spent in host requests) and memory of each plugin call.
    pub plugin_limits: PluginLimits,
    /// The protocols live sessions open with, built by the composition root; a kind
    /// without one opens through the engine's built-in dialects, if it has one.
    pub protocols: ProtocolRegistry,
}

impl SharedOptions {
    /// Options with `secret_stores` and every other knob at its default.
    pub fn new(secret_stores: Arc<dyn SecretStores>) -> SharedOptions {
        SharedOptions {
            settings_path: None,
            transform_worker: None,
            transform_deadline: Duration::from_secs(30),
            dynamic_values: None,
            secret_store: secret_stores,
            data_dir: None,
            data_dir_fs: None,
            auth_clock: None,
            auth_entropy: None,
            proxy_resolver: None,
            network: None,
            script_limits: sendrook_script::Limits::default(),
            script_writes_in_memory: false,
            command_path: None,
            command_path_fn: None,
            git_program: None,
            git_env: vec![],
            plugin_limits: PluginLimits::default(),
            protocols: ProtocolRegistry::default(),
        }
    }

    /// Folder of the settings file (the theme store lives under it); `None` when the
    /// settings stay in memory.
    pub fn settings_dir(&self) -> Option<PathBuf> {
        self.settings_path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
    }
}

/// A change of engine state outside the workspace files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// The cookie jar changed; `revision` is its new revision.
    CookiesChanged { revision: u64 },
    /// Sign-in flow `flow_id` progressed: `pending`, `slow_down`, `done` or `error`.
    OAuth2Progress { flow_id: String, status: String },
}

/// State shared by every engine of the process (one per open workspace root):
/// the runtime, the user settings and the request console.
pub struct EngineShared {
    runtime: OwnedRuntime,
    pub(crate) options: SharedOptions,
    pub(crate) settings: settings::SettingsState,
    pub(crate) console: Arc<console::ConsoleStore>,
    pub(crate) network: network::NetworkCache,
    /// TLS client configs built by the sends of every engine over this state.
    pub(crate) tls: Arc<sendrook_http::TlsConfigs>,
    /// Where saves of every engine of the app put the files they drop; `None`
    /// deletes them directly.
    pub(crate) trash: RwLock<Option<Arc<dyn TrashBin>>>,
    /// Prompt answers the user asked to keep, by workspace id and variable name; in
    /// memory only, so they last until the app quits.
    pub(crate) prompts:
        std::sync::Mutex<std::collections::BTreeMap<(sendrook_model::Id, String), String>>,
    /// Temp files of the responses kept by every engine over this state.
    pub(crate) response_files: Arc<response::ResponseFiles>,
    /// The open history database; `None` without a data folder or when it did not open.
    pub(crate) history: RwLock<Option<Arc<history::HistoryState>>>,
    /// Why the history database did not open.
    pub(crate) history_off: RwLock<Option<history::HistoryOff>>,
    pub(crate) history_changes: broadcast::Sender<sendrook_model::HistoryChanged>,
    /// The data folder in effect for this process (see [`EngineShared::data_dir`]).
    pub(crate) data_dir: Option<PathBuf>,
    pub(crate) data_dir_warnings: Vec<sendrook_model::Diagnostic>,
    pub(crate) data_dir_notice: std::sync::Mutex<Option<sendrook_model::DataDirNotice>>,
    /// Threads running script jobs, started by the first send that has scripts.
    pub(crate) script_pool: std::sync::OnceLock<sendrook_script::Pool>,
    /// Colour themes and the theme in use.
    pub(crate) themes: themes::ThemeRegistry,
    /// Installed plugins and the plugin sandbox.
    pub(crate) plugins: plugins::PluginRegistry,
    /// Next undo handle of every session over this state, so a handle from a
    /// previous session never matches a new delete.
    pub(crate) undo_ids: AtomicU32,
    /// Ids of history entries and runs, sorting in the order they were made.
    pub(crate) ids: sendrook_model::MonotonicIds,
}

impl EngineShared {
    /// Starts the runtime and loads the user settings from `options.settings_path`;
    /// a file that does not load gives the defaults and [`EngineShared::settings_error`],
    /// and so do history limits out of range for the history limits alone.
    /// A pending data folder move is applied before the history store opens.
    pub fn new(options: SharedOptions) -> Result<Arc<EngineShared>, EngineError> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(EngineError::Runtime)?;
        let (mut user, load_error) = match options
            .settings_path
            .as_deref()
            .map(Engine::load_user_settings)
        {
            Some(Ok(user)) => (user, None),
            Some(Err(e)) => (Default::default(), Some(e)),
            None => (Default::default(), None),
        };
        let load_error = match (load_error, user.history.validate()) {
            (None, Err(e)) => {
                user.history = sendrook_model::HistorySettings::default();
                Some(settings::limit_error(e))
            }
            (load_error, _) => load_error,
        };
        let save = |s: &sendrook_model::UserSettings| {
            options.settings_path.as_deref().map_or(Ok(()), |path| {
                settings::save_user_settings(path, s)
                    .map_err(|e| std::io::Error::other(e.to_string()))
            })
        };
        let startup = sendrook_storage::data_dir::start(
            options.data_dir.as_deref(),
            options.data_dir_fs.as_deref(),
            &mut user,
            &save,
        );
        let console = Arc::new(console::ConsoleStore::default());
        let history_changes = broadcast::channel(16).0;
        let (history, history_off) = history::open(
            startup.dir.as_deref(),
            &user.history,
            &console,
            &history_changes,
        );
        let themes = themes::ThemeRegistry::default();
        let plugins = plugins::load(&options, &mut user, &themes);
        let settings = if options.settings_path.is_some() {
            settings::SettingsState::loaded(user, load_error)
        } else {
            settings::SettingsState::default()
        };
        Ok(Arc::new(EngineShared {
            runtime: OwnedRuntime {
                handle: rt.handle().clone(),
                rt: std::sync::Mutex::new(Some(rt)),
            },
            options,
            settings,
            console,
            network: Default::default(),
            tls: Default::default(),
            trash: RwLock::new(None),
            prompts: Default::default(),
            response_files: Default::default(),
            history: RwLock::new(history),
            history_off: RwLock::new(history_off),
            history_changes,
            data_dir: startup.dir,
            data_dir_warnings: startup.warnings,
            data_dir_notice: std::sync::Mutex::new(startup.notice),
            script_pool: std::sync::OnceLock::new(),
            themes,
            plugins,
            undo_ids: AtomicU32::new(0),
            ids: Default::default(),
        }))
    }

    /// Stops the runtime (its tasks are dropped, so are the engines and servers they held),
    /// the OS proxy watcher and the history database, for a process that goes on after its app is done with this
    /// state: the desktop app never drops its managed state before the process exits. Every
    /// engine over this state is unusable afterwards.
    pub fn shut_down(&self) {
        self.runtime.shut_down();
        self.network.clear();
        let history = self
            .history
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(history);
    }

    /// Ids that sort in the order they were made, shared by every engine over this state.
    pub fn ids(&self) -> &sendrook_model::MonotonicIds {
        &self.ids
    }

    /// Deletes the spilled bodies of the responses every engine over this state still
    /// keeps (reading them then fails): for an app about to quit, which drops nothing.
    pub fn remove_response_files(&self) {
        self.response_files.remove_all();
    }

    /// Why the settings file did not load (defaults are in use), until it is rewritten.
    pub fn settings_error(&self) -> Option<EngineError> {
        self.settings.error()
    }

    /// `PATH` of child processes (MCP stdio servers, Git): `command_path`, else what
    /// `command_path_fn` gives, else `None` for the process `PATH`. Blocking: the
    /// app's `command_path_fn` may wait for its login shell.
    pub(crate) fn command_path(&self) -> Option<String> {
        match (&self.options.command_path, &self.options.command_path_fn) {
            (Some(path), _) => Some(path.clone()),
            (None, Some(resolve)) => resolve(),
            (None, None) => None,
        }
    }
}

/// Owns its tokio runtime (in [`EngineShared`]) so sync callers (CLI) and async callers
/// (GUI) share one pipeline; file work runs on its blocking pool, never on the caller's
/// thread. Safe to drop inside an async context.
pub struct Engine {
    /// `None` until a workspace or request file is opened.
    session: Arc<Mutex<Option<Session>>>,
    /// Root and file index of the session, kept beside it so sync lookups never
    /// wait on a save or reload holding `session` over file IO.
    paths: Arc<Paths>,
    responses: Arc<response::ResponseStore>,
    events: broadcast::Sender<WorkspaceEvent>,
    handle: Handle,
    shared: Arc<EngineShared>,
    transform: Arc<transform::TransformState>,
    /// Set when [`WorkspaceRegistry`] starts a new session for a root: the next write
    /// of a window entry in `local.yaml` drops every window but `main`.
    prune_windows: Arc<AtomicBool>,
    /// Cookie and sign-in changes of this engine ([`Engine::subscribe_events`]).
    engine_events: broadcast::Sender<EngineEvent>,
    /// Cookie jar of the session's workspace.
    cookies: Arc<cookies::CookieState>,
    /// OAuth2 tokens in memory, single-flight locks and live sign-in flows.
    oauth2: Arc<oauth2::OAuth2State>,
    /// Compiled JSON Schema and OpenAPI files of assertions.
    schemas: assertions::schema::SchemaCache,
    /// Introspected GraphQL schemas of the open workspace.
    graphql_schemas: Arc<graphql::SchemaCache>,
    /// gRPC descriptor pools of the open workspace.
    grpc_pools: Arc<grpc::PoolCache>,
    /// Loaded WSDLs of the open workspace.
    soap_wsdls: Arc<soap::SoapCache>,
    /// Live WebSocket/SSE/gRPC/MCP sessions of the open workspace.
    live_sessions: session::Registry,
    /// Spec files changed on disk ([`Engine::subscribe_specs`]).
    spec_events: broadcast::Sender<sendrook_model::SpecChanged>,
    /// Path → revision of the spec files this engine wrote, so the watcher skips them.
    spec_seen: Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>,
    /// Template files changed ([`Engine::subscribe_templates`]).
    template_events: broadcast::Sender<sendrook_model::TemplatesChanged>,
    /// Path → revision of the template files this engine wrote last (`None` = the
    /// engine removed or renamed it away), so the watcher skips them.
    template_seen: Arc<std::sync::Mutex<std::collections::BTreeMap<String, Option<String>>>>,
    /// Told about the files this engine writes ([`Engine::set_own_writes`]).
    own_writes: Arc<RwLock<Option<Arc<dyn OwnWrites>>>>,
    /// Source control status, its subscribers and the Git operations running.
    git: Arc<git::GitState>,
}

/// The open workspace (or a synthetic one wrapping a standalone request file).
/// Replaced as a whole when another workspace is opened.
pub(crate) struct Session {
    /// Base for relative paths in requests: the workspace root or the file's directory.
    root: PathBuf,
    workspace: Workspace,
    index: FileIndex,
    read_only: bool,
    drafts: drafts::Drafts,
    /// Each draft in conflict with its file: the request as read before the file
    /// changed, which the draft and the disk both started from.
    conflict_bases: std::collections::BTreeMap<sendrook_model::Id, sendrook_model::Request>,
    undo: undo::UndoStack,
    /// Kept only so the watcher stops when the session is dropped.
    _watcher: Option<watch::WatchHandle>,
    /// Chained responses of this session: gone when the workspace is reopened.
    chain: chain::ChainCache,
    /// Bumped by every write of variables/environments/container config and every
    /// reload changing them; a new session starts at 0. Selecting an environment
    /// does not bump it.
    vars_revision: u64,
    /// `active_env` of `local.yaml`, as last read or written by this session.
    active_env: Option<sendrook_model::Id>,
    /// `env_values` of `local.yaml`, as last read or written by this session.
    env_values: std::collections::BTreeMap<sendrook_model::Id, sendrook_model::Variables>,
    /// `file_change` of `local.yaml`, as last read or written by this session.
    file_change: Option<sendrook_model::FileChangePolicy>,
    /// `reload_on_change` of `local.yaml`, as last read or written by this session.
    reload_on_change: bool,
    /// With `reload_on_change` off: each loaded request whose file changed since,
    /// as now on disk. The model keeps the loaded version; a write puts this one
    /// back unless it changed the request, so the outside change is never lost.
    kept: std::collections::BTreeMap<sendrook_model::Id, sendrook_model::Request>,
    /// Secret values read from the store by sends of this session.
    secrets: vars::SecretCache,
    /// Collection and global values scripts set in this session.
    script_vars: vars::ScriptOverlay,
    /// The pending import preview (one slot: a newer preview replaces it).
    import: Option<import::Pending>,
    /// The pending spec sync preview (one slot: a newer preview replaces it).
    spec_sync: Option<spec_sync::Pending>,
    /// `workspace.trash_unavailable` warnings of the last write.
    untrashed: Vec<sendrook_model::Diagnostic>,
    /// The user chose not to run this workspace's scripts, for this session only.
    trust_denied: bool,
}

impl Session {
    /// Fresh session state (no drafts, no undo history) for `opened` at `root`.
    pub(crate) fn new(root: PathBuf, opened: Opened, watcher: Option<watch::WatchHandle>) -> Self {
        // Blocking, but `local.yaml` is a few lines.
        let local = sendrook_workspace::read_local(&root).unwrap_or_default();
        Session {
            root,
            workspace: opened.workspace,
            index: opened.file_index,
            read_only: opened.read_only,
            drafts: drafts::Drafts::default(),
            conflict_bases: std::collections::BTreeMap::new(),
            undo: undo::UndoStack::default(),
            _watcher: watcher,
            chain: chain::ChainCache::default(),
            vars_revision: 0,
            active_env: local.active_env,
            env_values: local.env_values,
            file_change: local.file_change,
            reload_on_change: local.reload_on_change,
            kept: std::collections::BTreeMap::new(),
            secrets: vars::SecretCache::default(),
            script_vars: vars::ScriptOverlay::default(),
            import: None,
            spec_sync: None,
            untrashed: vec![],
            trust_denied: false,
        }
    }
}

/// Root and file index of the open session, if any.
pub(crate) type Paths = RwLock<Option<(PathBuf, FileIndex)>>;

/// Makes `paths` follow `s`; called wherever the session or its index is replaced.
pub(crate) fn publish(paths: &Paths, s: &Session) {
    *paths.write().unwrap_or_else(PoisonError::into_inner) =
        Some((s.root.clone(), s.index.clone()));
}

/// The engine runtime; shut down without blocking, so dropping inside async never panics.
struct OwnedRuntime {
    rt: std::sync::Mutex<Option<Runtime>>,
    handle: Handle,
}

impl OwnedRuntime {
    fn shut_down(&self) {
        let rt = self
            .rt
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(rt) = rt {
            rt.shutdown_background();
        }
    }
}

impl Drop for OwnedRuntime {
    fn drop(&mut self) {
        self.shut_down();
    }
}

impl Engine {
    /// An engine with its own [`EngineShared`] over `options`.
    pub fn new(options: SharedOptions) -> Result<Engine, EngineError> {
        Ok(Engine::with_shared(EngineShared::new(options)?))
    }

    /// An engine (no session yet) over `shared`.
    pub fn with_shared(shared: Arc<EngineShared>) -> Engine {
        let (events, _) = broadcast::channel(16);
        let paths: Arc<Paths> = Arc::new(RwLock::new(None));
        Engine {
            git: Arc::new(git::GitState::new(
                Arc::clone(&paths),
                Arc::downgrade(&shared),
            )),
            session: Arc::new(Mutex::new(None)),
            paths,
            responses: Arc::default(),
            events,
            handle: shared.runtime.handle.clone(),
            shared,
            transform: Arc::default(),
            prune_windows: Arc::default(),
            engine_events: broadcast::channel(16).0,
            cookies: Arc::default(),
            oauth2: Arc::default(),
            schemas: assertions::schema::SchemaCache::default(),
            graphql_schemas: Arc::default(),
            grpc_pools: Arc::default(),
            soap_wsdls: Arc::default(),
            live_sessions: session::Registry::default(),
            spec_events: broadcast::channel(16).0,
            spec_seen: Arc::default(),
            template_events: broadcast::channel(16).0,
            template_seen: Arc::default(),
            own_writes: Arc::default(),
        }
    }

    /// Another handle on the same engine state, for work that outlives a call: a live
    /// session re-runs `prepare` on every reconnect, so auth, cookies and pre-request
    /// scripts see current state. Every field is an `Arc`, so both handles see one state.
    pub(crate) fn share(&self) -> Engine {
        Engine {
            session: Arc::clone(&self.session),
            paths: Arc::clone(&self.paths),
            responses: Arc::clone(&self.responses),
            events: self.events.clone(),
            handle: self.handle.clone(),
            shared: Arc::clone(&self.shared),
            transform: Arc::clone(&self.transform),
            prune_windows: Arc::clone(&self.prune_windows),
            engine_events: self.engine_events.clone(),
            cookies: Arc::clone(&self.cookies),
            oauth2: Arc::clone(&self.oauth2),
            schemas: self.schemas.clone(),
            graphql_schemas: Arc::clone(&self.graphql_schemas),
            grpc_pools: Arc::clone(&self.grpc_pools),
            soap_wsdls: Arc::clone(&self.soap_wsdls),
            live_sessions: self.live_sessions.clone(),
            spec_events: self.spec_events.clone(),
            spec_seen: Arc::clone(&self.spec_seen),
            template_events: self.template_events.clone(),
            template_seen: Arc::clone(&self.template_seen),
            own_writes: Arc::clone(&self.own_writes),
            git: Arc::clone(&self.git),
        }
    }

    /// Records that this engine left the template file `path` at `revision` (`None` =
    /// absent), so the watcher does not report it.
    pub(crate) fn note_template_write(&self, path: &str, revision: Option<String>) {
        self.template_seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.to_owned(), revision);
    }

    pub fn shared(&self) -> &Arc<EngineShared> {
        &self.shared
    }

    /// Makes `hook` (`None` = nobody) hear of the files this engine and every
    /// [`Engine::share`] of it write.
    pub fn set_own_writes(&self, hook: Option<Arc<dyn OwnWrites>>) {
        *self
            .own_writes
            .write()
            .unwrap_or_else(PoisonError::into_inner) = hook;
    }

    /// The hook of [`Engine::set_own_writes`], if one is set.
    pub(crate) fn own_writes(&self) -> Option<Arc<dyn OwnWrites>> {
        self.own_writes
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Workspace model and root of the open session; `None` without one.
    pub async fn session_workspace(&self) -> Option<(Workspace, PathBuf)> {
        workspace_of(&self.session).await
    }

    /// A handle on this engine's session that does not keep the engine alive.
    pub fn downgrade(&self) -> WeakEngine {
        WeakEngine {
            session: Arc::downgrade(&self.session),
        }
    }

    /// Makes every engine over this engine's [`EngineShared`] put the files its
    /// saves drop into `bin` (e.g. [`OsTrash`]) instead of deleting them.
    pub fn with_trash(self, bin: Arc<dyn TrashBin>) -> Self {
        *self
            .shared
            .trash
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(bin);
        self
    }

    /// Every later cookie jar and sign-in flow change of this engine.
    pub fn subscribe_events(&self) -> broadcast::Receiver<EngineEvent> {
        self.engine_events.subscribe()
    }

    /// Opens the workspace at `dir` and starts watching it; a checkout without an
    /// active environment gets the workspace's `default_env` (when it still exists).
    pub async fn open_workspace(&self, dir: &Path) -> Result<WorkspaceSnapshot, EngineError> {
        let dir = dir.to_path_buf();
        let (root, opened, watching) = self
            .blocking(move || {
                let opened = sendrook_workspace::open(&dir)?;
                let root = root_of(&dir);
                apply_default_env(&root, &opened.workspace)?;
                let watching = watch::watch(&root);
                Ok::<_, EngineError>((root, opened, watching))
            })
            .await??;
        Ok(self.install(root, opened, watching).await)
    }

    /// Creates a workspace named `name` at `dir` from `template` and opens it.
    pub async fn create_workspace(
        &self,
        dir: &Path,
        name: &str,
        template: WorkspaceTemplate,
    ) -> Result<WorkspaceSnapshot, EngineError> {
        self.create_workspace_with(dir, name, template, CreateOptions::default())
            .await
    }

    /// [`Engine::create_workspace`], then what New Workspace adds: the general
    /// `.gitignore` entries and a Git repository with a first commit of the files
    /// created, made only in a folder that was missing or empty and is not inside a
    /// Git work tree. A Git step skipped or failing is a warning of the snapshot.
    pub async fn create_workspace_with(
        &self,
        dir: &Path,
        name: &str,
        template: WorkspaceTemplate,
        options: CreateOptions,
    ) -> Result<WorkspaceSnapshot, EngineError> {
        let (dir, name) = (dir.to_path_buf(), name.to_owned());
        let shared = Arc::clone(&self.shared);
        let (root, opened, watching) = self
            .blocking(move || {
                // Read before `create` makes the folder: only a new one becomes a repository.
                let fresh = !std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some());
                let mut opened = sendrook_workspace::create(&dir, &name)?;
                ops::apply_template(&dir, &mut opened, template)?;
                if options.gitignore {
                    sendrook_workspace::add_gitignore_lines(&dir, &git::GITIGNORE_GENERAL)?;
                }
                if options.git {
                    let mut files: Vec<&Path> = opened.file_index.files().collect();
                    files.push(Path::new(".gitignore"));
                    let program = git::program(&shared);
                    let env = &shared.options.git_env;
                    let warning = git::init_repo(&program, env, &dir, &name, fresh, &files);
                    opened.warnings.extend(warning);
                }
                let root = root_of(&dir);
                let watching = watch::watch(&root);
                Ok::<_, EngineError>((root, opened, watching))
            })
            .await??;
        let snapshot = self.install(root, opened, watching).await;
        // A workspace the user creates is trusted.
        self.trust(&*self.session().await?)?;
        Ok(snapshot)
    }

    /// Sync [`Engine::create_workspace`] with an empty template, for the CLI;
    /// refuses to run inside an async runtime.
    pub fn create_workspace_blocking(
        &self,
        dir: &Path,
        name: &str,
    ) -> Result<WorkspaceSnapshot, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle
            .block_on(self.create_workspace(dir, name, WorkspaceTemplate::Empty))
    }

    /// Makes `opened` the session (dropping the previous one) and starts its watcher,
    /// set up by [`watch::watch`] on the blocking pool.
    async fn install(
        &self,
        root: PathBuf,
        mut opened: Opened,
        watching: Option<watch::Watching>,
    ) -> WorkspaceSnapshot {
        let snapshot = WorkspaceSnapshot {
            tree: tree_of(&root, &opened.workspace, opened.read_only),
            warnings: std::mem::take(&mut opened.warnings),
        };
        let watcher = watching.map(|w| watch::start(self, &root, w));
        self.set_session(
            &mut *self.session.lock().await,
            Session::new(root, opened, watcher),
        );
        snapshot
    }

    /// Puts `s` in `slot` (the locked session) as the open session.
    pub(crate) fn set_session(&self, slot: &mut Option<Session>, s: Session) {
        publish(&self.paths, &s);
        self.cookies.open(s.workspace.id);
        self.graphql_schemas.clear();
        self.soap_wsdls.clear();
        self.grpc_pools.clear();
        self.live_sessions.close_all();
        *slot = Some(s);
    }

    /// The open session, or `engine.no_workspace`.
    pub(crate) async fn session(&self) -> Result<MappedMutexGuard<'_, Session>, EngineError> {
        MutexGuard::try_map(self.session.lock().await, Option::as_mut)
            .map_err(|_| EngineError::NoWorkspace)
    }

    /// The session slot for sync callers; inside a runtime only when uncontended.
    pub(crate) fn session_slot_sync(&self) -> Result<MutexGuard<'_, Option<Session>>, EngineError> {
        if Handle::try_current().is_ok() {
            self.session
                .try_lock()
                .map_err(|_| EngineError::BlockingInAsync)
        } else {
            Ok(self.session.blocking_lock())
        }
    }

    /// Runs `f` on the engine's blocking pool.
    pub async fn blocking<T, F>(&self, f: F) -> Result<T, EngineError>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        self.handle
            .spawn_blocking(f)
            .await
            .map_err(|e| EngineError::Internal(e.to_string()))
    }

    /// The API key saved for assistant `provider` in the secret store of the open
    /// workspace (`None` when none is saved), read on the blocking pool;
    /// `engine.no_workspace` without one, `secret.*` when the store cannot be read.
    /// The only secret read outside a send: AI keys stay write-only from IPC.
    pub async fn ai_api_key(
        &self,
        provider: sendrook_model::AiProvider,
    ) -> Result<Option<String>, EngineError> {
        let (store, key) = {
            let s = self.session().await?;
            let scope = sendrook_model::SecretScope::Ai { provider };
            let key = sendrook_storage::secret_key(&s.workspace.id, &scope, "api_key");
            (self.secret_store(&s.root), key)
        };
        Ok(self.blocking(move || store.get(&key)).await??)
    }

    /// The runtime the engine's async work runs on, for sync wrappers outside the engine.
    pub fn runtime_handle(&self) -> Handle {
        self.handle.clone()
    }
}

/// An engine held weakly ([`Engine::downgrade`]): work that must end with the engine.
#[derive(Clone)]
pub struct WeakEngine {
    session: Weak<Mutex<Option<Session>>>,
}

impl WeakEngine {
    /// Whether this is a handle on `engine`. The weak handle keeps the engine's
    /// allocation, so an engine built later never takes over its identity.
    pub fn is(&self, engine: &Engine) -> bool {
        std::ptr::eq(self.session.as_ptr(), Arc::as_ptr(&engine.session))
    }

    /// `None` once the engine is gone, else [`Engine::session_workspace`].
    pub async fn session_workspace(&self) -> Option<Option<(Workspace, PathBuf)>> {
        let session = self.session.upgrade()?;
        Some(workspace_of(&session).await)
    }
}

/// Workspace model and root of the session in `slot`, if one is open.
async fn workspace_of(slot: &Mutex<Option<Session>>) -> Option<(Workspace, PathBuf)> {
    (slot.lock().await.as_ref()).map(|s| (s.workspace.clone(), s.root.clone()))
}

/// Writes `ws.default_env` as `active_env` of `local.yaml` when that has none and the
/// environment exists. Blocking.
fn apply_default_env(root: &Path, ws: &Workspace) -> Result<(), EngineError> {
    let Some(id) = ws.default_env else {
        return Ok(());
    };
    if !ws.environments.iter().any(|e| e.id == id) {
        return Ok(());
    }
    // An unreadable `local.yaml` means no active environment, as on open: left as is.
    let Ok(mut local) = sendrook_workspace::read_local(root) else {
        return Ok(());
    };
    if local.active_env.is_none() {
        local.active_env = Some(id);
        sendrook_workspace::write_local(root, &local)?;
    }
    Ok(())
}

/// Absolute root for resolving relative request paths.
/// What New Workspace adds to a created workspace.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CreateOptions {
    /// A Git repository with a first commit of the workspace files.
    pub git: bool,
    /// The general `.gitignore` entries; the `.sendrook/` and `.env` lines are
    /// written either way.
    pub gitignore: bool,
}

/// Whether the `git` command line is installed (New Workspace offers a repository then).
pub fn git_available() -> bool {
    git::available(git::GIT)
}

/// The folder New Workspace creates for `name` in `parent`: `parent/<name trimmed>`;
/// `workspace.invalid_name` when the name is empty or not a single folder name.
pub fn new_workspace_dir(parent: &Path, name: &str) -> Result<PathBuf, EngineError> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(EngineError::WorkspaceInvalidName);
    }
    Ok(parent.join(name))
}

impl EngineShared {
    /// The data folder in effect (the `data_dir` setting when usable, else the default
    /// one); `None` without a data folder.
    pub fn data_dir(&self) -> Option<PathBuf> {
        self.data_dir.clone()
    }

    /// Problems with the configured data folder found at start-up.
    pub fn data_dir_warnings(&self) -> Vec<Diagnostic> {
        self.data_dir_warnings.clone()
    }

    /// What happened to the data folder at start-up (a move, its failure, a fallback);
    /// once, then `None`.
    pub fn take_data_dir_notice(&self) -> Option<DataDirNotice> {
        self.data_dir_notice
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

impl WorkspaceRegistry {
    /// Checks `target` (`None` = the default folder) and records it as the data folder
    /// to move to at the next start; the running engines keep the current one.
    pub async fn set_data_dir(
        &self,
        target: Option<PathBuf>,
        expected_revision: u64,
    ) -> Result<PendingDataDir, EngineError> {
        let shared = self.shared();
        let (default, current) = (shared.options.data_dir.clone(), shared.data_dir());
        let checked = self
            .blocking(move || sendrook_storage::data_dir::check(target, default, current))
            .await??;
        let mut count = 0;
        for root in self.live_roots() {
            if let Some(engine) = self.live(&root) {
                count += engine.dirty_requests().await.len();
            }
        }
        if count > 0 {
            return Err(EngineError::DataDirUnsaved { count });
        }
        let pending = PendingDataDir {
            target: checked.as_deref().map(path_str),
        };
        let engine = Engine::with_shared(Arc::clone(shared));
        let mut settings = engine.user_settings();
        settings.pending_data_dir = Some(pending.clone());
        self.blocking(move || engine.set_user_settings_checked(settings, expected_revision))
            .await??;
        Ok(pending)
    }
}

pub(crate) fn root_of(dir: &Path) -> PathBuf {
    dunce::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

pub(crate) fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Sidebar view of `ws`: collections in order, then their folders and requests.
pub(crate) fn tree_of(root: &Path, ws: &Workspace, read_only: bool) -> WorkspaceTree {
    WorkspaceTree {
        root: path_str(root),
        name: ws.name.clone(),
        read_only,
        nodes: ws
            .collections
            .iter()
            .map(|c| TreeNode {
                id: c.id,
                kind: NodeKind::Collection,
                name: c.name.clone(),
                method: None,
                url: None,
                request_kind: None,
                children: item_nodes(&c.items),
            })
            .collect(),
    }
}

fn item_nodes(items: &[Item]) -> Vec<TreeNode> {
    items
        .iter()
        .map(|item| match item {
            Item::Folder(f) => TreeNode {
                id: f.id,
                kind: NodeKind::Folder,
                name: f.name.clone(),
                method: None,
                url: None,
                request_kind: None,
                children: item_nodes(&f.items),
            },
            Item::Request(r) => TreeNode {
                id: r.id,
                kind: NodeKind::Request,
                name: r.name.clone(),
                method: Some(r.method.clone()),
                url: Some(r.url.clone()),
                request_kind: Some(r.kind),
                children: vec![],
            },
        })
        .collect()
}
