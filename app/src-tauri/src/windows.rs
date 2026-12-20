//! Windows of the app: the engine each one is bound to, who owns each response tab
//! (and example view), tab transfers between windows, and cleanup when one closes.
//! The caller of a command is always the `WebviewWindow` Tauri injects, never a label
//! sent by the webview.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineEvent, OwnWrites, SessionHandle,
};
use sendrook_mock::Mocks;
use sendrook_model::{
    ApiDesignOpen, ErrorInfo, Id, LoadReport, LoadTestOpen, LoadTestSection, MockEvent,
    ResponseView, RunReport, RunTarget, SendContext, SessionEvent, TabDetached, TabTransfer,
    WindowBootstrap, WindowLocalState, WindowReceipt, WindowTab, WindowTarget,
};
use tauri::{AppHandle, Emitter, EventTarget, Manager, Runtime, WebviewWindow};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::{
    AppState, CookiesChanged, ExtensionsSelect, SettingsSection, WorkspacesSelect, appearance,
    error_info, internal,
};

/// How long a detached tab waits for its new window to call `window_ready`.
pub const TRANSFER_TIMEOUT: Duration = Duration::from_secs(10);

/// How long an API Design window closing with the last main window of its engine has to
/// flush its editor (its `window_close`) before it is destroyed.
pub const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

/// Label and `local.yaml` key of the window declared in `tauri.conf.json`.
pub(crate) const MAIN: &str = "main";

/// Scheme and host Tauri serves the bundled UI from: its own scheme, or plain
/// `http://tauri.localhost` where the webview cannot register one.
pub const APP_ORIGIN: (&str, &str) = if cfg!(any(windows, target_os = "android")) {
    ("http", "tauri.localhost")
} else {
    ("tauri", "localhost")
};

/// Whether a webview may navigate to `url`: only to the app's own pages (the dev server
/// `dev_url` when given, the bundled UI otherwise), a `blob:` such a page made (the PDF
/// preview) or `about:srcdoc`/`about:blank` (the HTML preview frame), which load nothing
/// remote. Anything else, like a link from an untrusted description opened through the
/// webview's own menu, would load a foreign page that can call the app's commands.
pub fn navigation_allowed(url: &tauri::Url, dev_url: Option<&tauri::Url>) -> bool {
    if url.scheme() == "about" {
        return matches!(url.path(), "srcdoc" | "blank");
    }
    if url.scheme() == "blob" {
        return tauri::Url::parse(url.path())
            .is_ok_and(|inner| navigation_allowed(&inner, dev_url));
    }
    match dev_url {
        Some(dev) => {
            url.scheme() == dev.scheme()
                && url.host_str() == dev.host_str()
                && url.port_or_known_default() == dev.port_or_known_default()
        }
        None => {
            url.scheme() == APP_ORIGIN.0
                && url.host_str() == Some(APP_ORIGIN.1)
                && url.port().is_none()
        }
    }
}

/// Label of the settings window; at most one is open.
pub(crate) const SETTINGS: &str = "settings";

/// Label of the window managing the recent workspaces; at most one is open.
pub(crate) const WORKSPACES: &str = "workspaces";

/// Label of the Extensions window (themes and templates); at most one is open.
pub(crate) const EXTENSIONS: &str = "extensions";

/// What a window is for: a workspace window (sidebar vibrancy, overlaid title bar), the
/// settings window (native title bar), the workspaces window, the runner window, the
/// load test window, the API Design window, the Git window or the Extensions window (the
/// last six shaped like a workspace window).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Main,
    Settings,
    Workspaces,
    Runner,
    LoadTest,
    ApiDesign,
    Git,
    Extensions,
}

/// Label, page (relative to the app's own pages), sizes and kind of a window.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSpec {
    pub label: String,
    pub url: String,
    pub size: (f64, f64),
    pub min_size: (f64, f64),
    pub kind: WindowKind,
    /// macOS: where the traffic lights sit over the overlaid title bar (logical points from the
    /// top-left corner); `None` keeps the native title bar.
    pub traffic_light: Option<(f64, f64)>,
}

/// The traffic lights of a workspace window sit in the head of its floating sidebar; the same
/// position as the first window's in `tauri.macos.conf.json`.
const TRAFFIC_LIGHT: (f64, f64) = (21.0, 21.0);

impl WindowSpec {
    /// A workspace window shaped like `main`.
    pub fn main(label: &str) -> WindowSpec {
        WindowSpec {
            label: label.to_owned(),
            url: "index.html".into(),
            size: (1280.0, 800.0),
            min_size: (800.0, 500.0),
            kind: WindowKind::Main,
            traffic_light: Some(TRAFFIC_LIGHT),
        }
    }

    /// The settings window, opened on `section` when given.
    pub fn settings(section: Option<&str>) -> WindowSpec {
        let mut url = String::from("index.html?view=settings");
        if let Some(section) = section {
            url.push_str("&section=");
            url.push_str(&encode_uri_component(section));
        }
        WindowSpec {
            label: SETTINGS.into(),
            url,
            size: (720.0, 560.0),
            min_size: (600.0, 440.0),
            kind: WindowKind::Settings,
            traffic_light: None,
        }
    }

    /// The workspaces window, with `path` selected when given.
    pub fn workspaces(path: Option<&str>) -> WindowSpec {
        let mut url = String::from("index.html?view=workspaces");
        if let Some(path) = path {
            url.push_str("&path=");
            url.push_str(&encode_uri_component(path));
        }
        WindowSpec {
            label: WORKSPACES.into(),
            url,
            size: (880.0, 620.0),
            min_size: (720.0, 480.0),
            kind: WindowKind::Workspaces,
            traffic_light: Some(TRAFFIC_LIGHT),
        }
    }

    /// The runner window `label` on `target`, written `workspace` or `item:<id>`.
    pub fn runner(label: &str, target: RunTarget) -> WindowSpec {
        let target = match target {
            RunTarget::Workspace => "workspace".to_owned(),
            RunTarget::Item(id) => format!("item:{id}"),
        };
        WindowSpec {
            label: label.to_owned(),
            url: format!(
                "index.html?view=runner&target={}",
                encode_uri_component(&target)
            ),
            size: (1100.0, 720.0),
            min_size: (820.0, 520.0),
            kind: WindowKind::Runner,
            traffic_light: Some(TRAFFIC_LIGHT),
        }
    }

    /// The load test window `label` showing `open`:
    /// `index.html?view=loadtest&section=…[&target=…][&monitor=…][&run=…]`.
    pub fn load_test(label: &str, open: &LoadTestOpen) -> WindowSpec {
        let section = match open.section {
            LoadTestSection::Load => "load",
            LoadTestSection::Monitors => "monitors",
        };
        let mut url = format!("index.html?view=loadtest&section={section}");
        let target = open.target.map(|t| match t {
            RunTarget::Workspace => "workspace".to_owned(),
            RunTarget::Item(id) => format!("item:{id}"),
        });
        let params = [
            ("target", target),
            ("monitor", open.monitor_id.map(|id| id.to_string())),
            ("run", open.run_id.map(|id| id.to_string())),
        ];
        for (key, value) in params.into_iter().filter_map(|(k, v)| Some((k, v?))) {
            url.push_str(&format!("&{key}={}", encode_uri_component(&value)));
        }
        WindowSpec {
            label: label.to_owned(),
            url,
            size: (1280.0, 800.0),
            min_size: (900.0, 560.0),
            kind: WindowKind::LoadTest,
            traffic_light: Some(TRAFFIC_LIGHT),
        }
    }

    /// The API Design window `label` on `open`: `index.html?view=apidesign[&spec=…]`.
    pub fn api_design(label: &str, open: &ApiDesignOpen) -> WindowSpec {
        let mut url = String::from("index.html?view=apidesign");
        if let Some(spec) = &open.spec {
            url.push_str("&spec=");
            url.push_str(&encode_uri_component(spec));
        }
        WindowSpec {
            label: label.to_owned(),
            url,
            size: (1280.0, 800.0),
            min_size: (900.0, 560.0),
            kind: WindowKind::ApiDesign,
            traffic_light: Some(TRAFFIC_LIGHT),
        }
    }

    /// The Git window `label`: `index.html?view=git`.
    pub fn git(label: &str) -> WindowSpec {
        WindowSpec {
            label: label.to_owned(),
            url: "index.html?view=git".into(),
            size: (1100.0, 720.0),
            min_size: (820.0, 520.0),
            kind: WindowKind::Git,
            traffic_light: Some(TRAFFIC_LIGHT),
        }
    }

    /// The Extensions window, showing `item` when given:
    /// `index.html?view=extensions[&item=…]`.
    pub fn extensions(item: Option<&str>) -> WindowSpec {
        let mut url = String::from("index.html?view=extensions");
        if let Some(item) = item {
            url.push_str("&item=");
            url.push_str(&encode_uri_component(item));
        }
        WindowSpec {
            label: EXTENSIONS.into(),
            url,
            size: (1100.0, 720.0),
            min_size: (820.0, 520.0),
            kind: WindowKind::Extensions,
            traffic_light: Some(TRAFFIC_LIGHT),
        }
    }
}

/// `s` escaped like JavaScript's `encodeURIComponent`, so the UI reads it back unchanged.
fn encode_uri_component(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Creates the hidden window `spec` describes; the UI shows it once rendered.
pub fn build_window<R: Runtime>(
    app: &AppHandle<R>,
    spec: WindowSpec,
) -> tauri::Result<WebviewWindow<R>> {
    let url = tauri::WebviewUrl::App(spec.url.into());
    let builder = tauri::WebviewWindowBuilder::new(app, spec.label, url)
        .title("Sendrook")
        .inner_size(spec.size.0, spec.size.1)
        .min_inner_size(spec.min_size.0, spec.min_size.1)
        .visible(false);
    #[cfg(target_os = "macos")]
    let builder = match spec.traffic_light {
        None => builder,
        Some((x, y)) => {
            use tauri::window::{Color, Effect, EffectState, EffectsBuilder};
            let builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true)
                .traffic_light_position(tauri::LogicalPosition::new(x, y))
                .transparent(true)
                .background_color(Color(0, 0, 0, 0));
            // Vibrancy needs a real NSWindow; the test runtime has none.
            if std::any::TypeId::of::<R>() == std::any::TypeId::of::<tauri::Wry>() {
                builder.effects(
                    EffectsBuilder::new()
                        .effect(Effect::Sidebar)
                        .state(EffectState::FollowsWindowActiveState)
                        .build(),
                )
            } else {
                builder
            }
        }
    };
    builder.build()
}

/// The engine a window works on and its key in `local.yaml`.
struct Binding {
    engine: Arc<Engine>,
    key: String,
    /// Tabs the window opens with until it saves its own (`window_open` on a request).
    initial: Vec<WindowTab>,
    /// Its UI answers window events: it called `window_bootstrap` since its page last
    /// started loading.
    booted: bool,
}

/// A response tab or example view and the window that owns it.
struct Tab {
    owner: String,
    /// Request last sent in the tab.
    request: Option<Id>,
    /// Running send: its number and cancellation.
    sending: Option<(u64, CancellationToken)>,
    /// Last response shown in the tab, handed over on transfer.
    view: Option<ResponseView>,
}

/// A tab on its way from `source` to the new window `target`.
struct Transfer {
    source: String,
    target: String,
    tab: WindowTab,
    deadline: Instant,
}

/// The run of a runner window: the one running (`cancel` set while it runs) and the
/// report of the last one that completed.
struct RunSlot {
    id: String,
    cancel: Option<CancellationToken>,
    last: Option<RunReport>,
}

/// The load test of a load test window: the one running (its id and cancellation) and
/// the report of the last one that ended.
#[derive(Default)]
struct LoadSlot {
    running: Option<(String, CancellationToken)>,
    last: Option<LoadReport>,
}

/// The session of a tab: what sends on it (none while its handshake runs), what
/// cancels it, and what tells that it ended (the engine freed the tab).
pub(crate) struct SessionSlot {
    handle: Option<SessionHandle>,
    cancel: CancellationToken,
    ended: CancellationToken,
}

/// Capacity of the event channel of one session.
const SESSION_EVENTS: usize = 256;

/// Window bindings, tab owners, pending transfers and runs.
#[derive(Default)]
pub(crate) struct Windows {
    /// Held by every emit of the app. tauri queues an emit that overlaps another one for
    /// its Rust listeners, delivers it only at a later emit and then to every window
    /// (tauri-apps/tauri#15759), so the app emits one at a time. One lock per app: the
    /// emits run on the async runtime every app of the process shares, so a lock held
    /// by one app (a slow Rust listener) must not park the others' tasks.
    emitting: Mutex<()>,
    bound: Mutex<HashMap<String, Binding>>,
    tabs: Mutex<HashMap<String, Tab>>,
    transfers: Mutex<HashMap<Id, Transfer>>,
    /// Engines whose workspace events are already forwarded.
    forwarded: Mutex<Vec<Weak<Engine>>>,
    /// The mock servers of each engine, made on first use.
    mocks: Mutex<Vec<(Weak<Engine>, Arc<Mocks>)>>,
    sends: Mutex<u64>,
    /// The main windows in focus order, the one focused last at the end.
    main_focus: Mutex<Vec<String>>,
    /// The main or load test window focused last (receives monitor failure cards).
    last_focused: Mutex<Option<String>>,
    /// Run slot of each runner window, by label.
    runs: Mutex<HashMap<String, RunSlot>>,
    /// Load slot of each load test window, by label.
    loads: Mutex<HashMap<String, LoadSlot>>,
    /// Live sessions, by window label and tab.
    sessions: Mutex<HashMap<(String, String), SessionSlot>>,
}

impl Windows {
    /// Drops every window binding with the engines, mock servers, runs, load tests and live
    /// sessions it holds.
    pub(crate) fn clear(&self) {
        let bound = std::mem::take(&mut *lock(&self.bound));
        let tabs = std::mem::take(&mut *lock(&self.tabs));
        let transfers = std::mem::take(&mut *lock(&self.transfers));
        let mocks = std::mem::take(&mut *lock(&self.mocks));
        let runs = std::mem::take(&mut *lock(&self.runs));
        let loads = std::mem::take(&mut *lock(&self.loads));
        let sessions = std::mem::take(&mut *lock(&self.sessions));
        drop((bound, tabs, transfers, mocks, runs, loads, sessions));
    }

    /// The main window focused last.
    fn last_main(&self) -> Option<String> {
        lock(&self.main_focus).last().cloned()
    }
}

/// Whether `label` names a main (workspace) window.
fn is_main(label: &str) -> bool {
    label == MAIN || label.starts_with("workspace-")
}

/// Whether `label` names a runner window.
fn is_runner(label: &str) -> bool {
    label.starts_with(RUNNER_PREFIX)
}

const RUNNER_PREFIX: &str = "runner-";

/// Label prefix of the load test windows.
pub(crate) const LOADTEST_PREFIX: &str = "loadtest-";

/// Whether `label` names a load test window.
pub(crate) fn is_load_test(label: &str) -> bool {
    label.starts_with(LOADTEST_PREFIX)
}

/// Label prefix of the API Design windows.
const APIDESIGN_PREFIX: &str = "apidesign-";

/// Whether `label` names an API Design window.
fn is_api_design(label: &str) -> bool {
    label.starts_with(APIDESIGN_PREFIX)
}

/// Label prefix of the Git windows.
const GIT_PREFIX: &str = "git-";

/// Whether `label` names a Git window.
fn is_git(label: &str) -> bool {
    label.starts_with(GIT_PREFIX)
}

/// Labels of the open main windows.
fn main_windows<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    app.webview_windows()
        .into_keys()
        .filter(|l| is_main(l))
        .collect()
}

/// Whether a main window is open (the settings and workspaces windows do not count).
pub(crate) fn has_main<R: Runtime>(app: &AppHandle<R>) -> bool {
    !main_windows(app).is_empty()
}

/// The window a monitor failure card goes to: the main or load test window focused
/// last, else the first main window by label; `None` without one.
pub(crate) fn alert_target<R: Runtime>(app: &AppHandle<R>) -> Option<String> {
    let last = lock(&app.state::<AppState>().windows.last_focused).clone();
    let open = app.webview_windows();
    if let Some(label) = last.filter(|l| open.contains_key(l)) {
        return Some(label);
    }
    open.into_keys().filter(|l| is_main(l)).min()
}

/// Whether a window of the app has the focus.
pub(crate) fn any_focused<R: Runtime>(app: &AppHandle<R>) -> bool {
    let windows = app.webview_windows();
    windows.values().any(|w| w.is_focused().unwrap_or(false))
}

/// The booted main window a permission question about the workspace of `engine` goes
/// to: of the booted main windows, those showing `engine` come first, then by focus
/// (the one focused last first, never focused ones after them by label); `None`
/// without one.
pub(crate) fn ask_target<R: Runtime>(
    app: &AppHandle<R>,
    engine: Option<&Arc<Engine>>,
) -> Option<String> {
    let state = app.state::<AppState>();
    let open = app.webview_windows();
    let focus = lock(&state.windows.main_focus).clone();
    let bound = lock(&state.windows.bound);
    bound
        .iter()
        .filter(|(l, b)| b.booted && is_main(l) && open.contains_key(*l))
        .min_by_key(|(l, b)| {
            let shows = engine.is_some_and(|e| Arc::ptr_eq(&b.engine, e));
            let rank = focus.iter().rev().position(|f| f == *l);
            (!shows, rank.unwrap_or(usize::MAX), (*l).clone())
        })
        .map(|(l, _)| l.clone())
}

/// Whether `label` is a main window that is open and has booted.
pub(crate) fn booted_main<R: Runtime>(app: &AppHandle<R>, label: &str) -> bool {
    let state = app.state::<AppState>();
    is_main(label)
        && app.get_webview_window(label).is_some()
        && lock(&state.windows.bound)
            .get(label)
            .is_some_and(|b| b.booted)
}

/// Sends `command` as `menu://command` to the main window focused last (any main window
/// when that one is gone); nothing without a main window.
pub(crate) fn run_command<R: Runtime>(app: &AppHandle<R>, command: String) -> tauri::Result<()> {
    let open = main_windows(app);
    let last = app.state::<AppState>().windows.last_main();
    let Some(label) = last
        .filter(|l| open.contains(l))
        .or_else(|| open.into_iter().next())
    else {
        return Ok(());
    };
    emit_to(
        app,
        &label,
        crate::menu::MENU_COMMAND_EVENT,
        crate::menu::MenuCommand { command },
    )
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn not_owned() -> ErrorInfo {
    error_info(EngineError::TabNotOwned)
}

fn transfer_failed() -> ErrorInfo {
    error_info(EngineError::TransferFailed)
}

impl AppState {
    /// Engine and window key of `label`; `main` starts on the idle engine, any other
    /// window must have been created by the app.
    fn binding(&self, label: &str) -> Result<(Arc<Engine>, String), ErrorInfo> {
        let mut bound = lock(&self.windows.bound);
        if let Some(b) = bound.get(label) {
            return Ok((Arc::clone(&b.engine), b.key.clone()));
        }
        if label != MAIN {
            return Err(internal(format!("unknown window {label}")));
        }
        let engine = Arc::clone(&self.idle);
        bound.insert(label.to_owned(), binding(Arc::clone(&engine), MAIN.into()));
        Ok((engine, MAIN.into()))
    }

    /// [`Self::binding`] of a window opening a workspace: a main window the app did not
    /// create starts on the idle engine with its label as key.
    fn opening_binding(&self, label: &str) -> Result<(Arc<Engine>, String), ErrorInfo> {
        if is_main(label) {
            lock(&self.windows.bound)
                .entry(label.to_owned())
                .or_insert_with(|| binding(Arc::clone(&self.idle), label.to_owned()));
        }
        self.binding(label)
    }

    /// Whether a window other than `label` is bound to `engine`.
    fn shown_elsewhere(&self, label: &str, engine: &Arc<Engine>) -> bool {
        lock(&self.windows.bound)
            .iter()
            .any(|(l, b)| l != label && Arc::ptr_eq(&b.engine, engine))
    }

    /// Binds window `label` (keeping its key) to `engine` and forwards the engine's
    /// workspace events to the windows bound to it.
    fn bind<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        label: &str,
        engine: Arc<Engine>,
    ) -> Result<(), ErrorInfo> {
        let (old, _) = self.binding(label)?;
        self.forward_workspace_events(app, &engine);
        if let Some(b) = lock(&self.windows.bound).get_mut(label) {
            b.engine = engine;
        }
        self.forget_sessions(label, &old);
        Ok(())
    }

    /// Cancels the sessions of window `label` on `engine` (handshakes included) and
    /// drops the session logs of every tab it owns, ended sessions included.
    fn forget_sessions(&self, label: &str, engine: &Engine) {
        let mut tabs: Vec<String> = (lock(&self.windows.tabs).iter())
            .filter(|(_, t)| t.owner == label)
            .map(|(id, _)| id.clone())
            .collect();
        lock(&self.windows.sessions).retain(|(l, tab), slot| {
            if l != label {
                return true;
            }
            slot.cancel.cancel();
            tabs.push(tab.clone());
            false
        });
        for tab in &tabs {
            engine.forget_session(tab);
        }
    }

    /// Opens request `id` as the session of `tab` in window `label` (its owner when the
    /// tab is new); each event goes out as `session://<tab>` to the tab's owner.
    pub(crate) async fn open_session<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        label: &str,
        tab: &str,
        id: Id,
        ctx: SendContext,
    ) -> Result<(), ErrorInfo> {
        let (engine, _) = self.binding(label)?;
        let key = (label.to_owned(), tab.to_owned());
        let (cancel, ended) = (CancellationToken::new(), CancellationToken::new());
        {
            // Under the tab lock: a transfer of the tab sees the handshake's slot.
            let tabs = lock(&self.windows.tabs);
            if tabs.get(tab).is_some_and(|t| t.owner != label) {
                return Err(not_owned());
            }
            let mut sessions = lock(&self.windows.sessions);
            if sessions.contains_key(&key) {
                return Err(error_info(EngineError::SessionBusy));
            }
            let slot = SessionSlot {
                handle: None,
                cancel: cancel.clone(),
                ended: ended.clone(),
            };
            sessions.insert(key.clone(), slot);
        }
        let (events, rx) = mpsc::channel(SESSION_EVENTS);
        let opened = (engine.open_session(tab, id, ctx, events, cancel.clone())).await;
        let mut sessions = lock(&self.windows.sessions);
        // Whoever cancels a handshake (disconnect, tab or window closed, workspace
        // switched) takes its slot; a session that got through stops on the cancel.
        let failed = match opened {
            Ok(handle) if !cancel.is_cancelled() => {
                if let Some(slot) = sessions.get_mut(&key) {
                    slot.handle = Some(handle);
                }
                None
            }
            Ok(_) => Some(EngineError::SessionNotOpen),
            Err(e) => {
                if !cancel.is_cancelled() {
                    sessions.remove(&key);
                }
                Some(e)
            }
        };
        drop(sessions);
        if let Some(e) = failed {
            ended.cancel();
            return Err(error_info(e));
        }
        let mut tabs = lock(&self.windows.tabs);
        let entry = tabs.entry(tab.to_owned()).or_insert_with(|| Tab {
            owner: label.to_owned(),
            request: None,
            sending: None,
            view: None,
        });
        entry.request = Some(id);
        drop(tabs);
        let forward = forward_session(app.clone(), label.to_owned(), tab.to_owned(), ended, rx);
        tauri::async_runtime::spawn(forward);
        Ok(())
    }

    /// The open session of `tab` in window `label`; `session.not_open` when it has none
    /// or its handshake still runs.
    pub(crate) fn session(&self, label: &str, tab: &str) -> Result<SessionHandle, ErrorInfo> {
        self.check_owner(label, tab)?;
        let sessions = lock(&self.windows.sessions);
        let slot = sessions.get(&(label.to_owned(), tab.to_owned()));
        slot.and_then(|s| s.handle.clone())
            .ok_or_else(|| error_info(EngineError::SessionNotOpen))
    }

    /// Closes the session of `tab` in window `label`, or cancels its handshake, and
    /// returns once it ended (the tab can open a session again); `session.not_open`
    /// when it has none.
    pub(crate) async fn close_session(&self, label: &str, tab: &str) -> Result<(), ErrorInfo> {
        self.check_owner(label, tab)?;
        let key = (label.to_owned(), tab.to_owned());
        let (handle, ended) = {
            let mut sessions = lock(&self.windows.sessions);
            let slot = sessions
                .get(&key)
                .ok_or_else(|| error_info(EngineError::SessionNotOpen))?;
            match slot.handle.clone() {
                Some(handle) => (Some(handle), slot.ended.clone()),
                None => {
                    slot.cancel.cancel();
                    let ended = slot.ended.clone();
                    sessions.remove(&key);
                    (None, ended)
                }
            }
        };
        if let Some(handle) = handle {
            handle.close(None, None).await.map_err(error_info)?;
        }
        ended.cancelled().await;
        Ok(())
    }

    fn labels_of(&self, engine: &Arc<Engine>) -> Vec<String> {
        lock(&self.windows.bound)
            .iter()
            .filter(|(_, b)| Arc::ptr_eq(&b.engine, engine))
            .map(|(label, _)| label.clone())
            .collect()
    }

    /// Main windows bound to `engine`.
    fn mains_of(&self, engine: &Arc<Engine>) -> Vec<String> {
        let mut labels = self.labels_of(engine);
        labels.retain(|l| is_main(l));
        labels
    }

    /// The runner, load test, API Design and Git windows that must close with main
    /// window `label`, and the Extensions window that must go idle with it: those of its
    /// engine when no other main window shows that engine.
    fn companions_left_by(&self, label: &str) -> Vec<String> {
        if !is_main(label) {
            return Vec::new();
        }
        let Some(engine) = lock(&self.windows.bound)
            .get(label)
            .map(|b| Arc::clone(&b.engine))
        else {
            return Vec::new();
        };
        let labels = self.labels_of(&engine);
        if labels.iter().any(|l| l != label && is_main(l)) {
            return Vec::new();
        }
        labels
            .into_iter()
            .filter(|l| {
                is_runner(l) || is_load_test(l) || is_api_design(l) || is_git(l) || l == EXTENSIONS
            })
            .collect()
    }

    /// Binds the Extensions window to `engine` (whether or not it is open yet) and
    /// forwards the engine's workspace events to it.
    fn bind_extensions<R: Runtime>(&self, app: &AppHandle<R>, engine: Arc<Engine>) {
        self.forward_workspace_events(app, &engine);
        let mut bound = lock(&self.windows.bound);
        match bound.get_mut(EXTENSIONS) {
            Some(b) => b.engine = engine,
            None => {
                bound.insert(
                    EXTENSIONS.to_owned(),
                    binding(engine, EXTENSIONS.to_owned()),
                );
            }
        }
    }

    /// The engine a window opened from `label` works on: the caller's own for a main
    /// window; otherwise that of the main window focused last, else of any main window,
    /// else the engine without a workspace.
    fn main_engine(&self, label: &str) -> Result<Arc<Engine>, ErrorInfo> {
        if is_main(label) {
            return Ok(self.binding(label)?.0);
        }
        let last = self.windows.last_main();
        let bound = lock(&self.windows.bound);
        let mut mains: Vec<(&String, &Binding)> =
            bound.iter().filter(|(l, _)| is_main(l)).collect();
        mains.sort_by_key(|(l, _)| (Some(*l) != last.as_ref(), *l));
        let engine = mains.first().map(|(_, b)| &b.engine).unwrap_or(&self.idle);
        Ok(Arc::clone(engine))
    }

    fn forward_workspace_events<R: Runtime>(&self, app: &AppHandle<R>, engine: &Arc<Engine>) {
        let mut forwarded = lock(&self.windows.forwarded);
        forwarded.retain(|w| w.strong_count() > 0);
        if forwarded.iter().any(|w| w.as_ptr() == Arc::as_ptr(engine)) {
            return;
        }
        forwarded.push(Arc::downgrade(engine));
        self.forward_cookie_events(app, engine);
        self.forward_spec_events(app, engine);
        self.forward_git_events(app, engine);
        self.forward_template_events(app, engine);
        let (mut events, weak, app) = (engine.subscribe(), Arc::downgrade(engine), app.clone());
        tauri::async_runtime::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(event) => {
                        let Some(engine) = weak.upgrade() else { break };
                        for label in app.state::<AppState>().labels_of(&engine) {
                            let _ = emit_to(&app, &label, "workspace://changed", event.clone());
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }

    /// Sends every cookie jar change of `engine` as `cookies://changed` to each window
    /// bound to it.
    fn forward_cookie_events<R: Runtime>(&self, app: &AppHandle<R>, engine: &Arc<Engine>) {
        let (mut events, weak) = (engine.subscribe_events(), Arc::downgrade(engine));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(EngineEvent::CookiesChanged { revision }) => {
                        let Some(engine) = weak.upgrade() else { break };
                        for label in app.state::<AppState>().labels_of(&engine) {
                            let payload = CookiesChanged { revision };
                            let _ = emit_to(&app, &label, "cookies://changed", payload);
                        }
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }

    /// Sends every spec file change of `engine` as `spec://changed` to each API Design
    /// window bound to it.
    fn forward_spec_events<R: Runtime>(&self, app: &AppHandle<R>, engine: &Arc<Engine>) {
        let (mut events, weak) = (engine.subscribe_specs(), Arc::downgrade(engine));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(changed) => {
                        let Some(engine) = weak.upgrade() else { break };
                        let labels = app.state::<AppState>().labels_of(&engine);
                        for label in labels.iter().filter(|l| is_api_design(l)) {
                            let _ = emit_to(&app, label, "spec://changed", changed.clone());
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }

    /// The mocks of `engine`, if it has any yet.
    fn mocks_if_any(&self, engine: &Arc<Engine>) -> Option<Arc<Mocks>> {
        let mut all = lock(&self.windows.mocks);
        all.retain(|(w, _)| w.strong_count() > 0);
        (all.iter())
            .find(|(w, _)| w.as_ptr() == Arc::as_ptr(engine))
            .map(|(_, m)| Arc::clone(m))
    }

    /// The mocks of `engine`; the first call makes them, makes them hear of the
    /// engine's own writes and forwards their events.
    fn mocks_of<R: Runtime>(&self, app: &AppHandle<R>, engine: &Arc<Engine>) -> Arc<Mocks> {
        let mut all = lock(&self.windows.mocks);
        all.retain(|(w, _)| w.strong_count() > 0);
        if let Some((_, m)) = all.iter().find(|(w, _)| w.as_ptr() == Arc::as_ptr(engine)) {
            return Arc::clone(m);
        }
        let mocks = Mocks::new();
        engine.set_own_writes(Some(Arc::clone(&mocks) as Arc<dyn OwnWrites>));
        self.forward_mock_events(app, engine, &mocks);
        all.push((Arc::downgrade(engine), Arc::clone(&mocks)));
        mocks
    }

    /// Sends every mock hit of `engine` as `mock://traffic` (`MockHit`) and every mock
    /// state change as `mock://changed` (`MockInfo`) to each API Design window bound to it.
    fn forward_mock_events<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        engine: &Arc<Engine>,
        mocks: &Mocks,
    ) {
        let (mut events, weak) = (mocks.subscribe_mocks(), Arc::downgrade(engine));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(event) => {
                        let Some(engine) = weak.upgrade() else { break };
                        let labels = app.state::<AppState>().labels_of(&engine);
                        for label in labels.iter().filter(|l| is_api_design(l)) {
                            let _ = match &event {
                                MockEvent::Traffic { hit } => {
                                    emit_to(&app, label, "mock://traffic", hit.clone())
                                }
                                MockEvent::Changed { info } => {
                                    emit_to(&app, label, "mock://changed", info.clone())
                                }
                            };
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }

    /// Sends every status change of `engine` as `git://changed` (`GitStatus`) to each
    /// main and Git window bound to it.
    fn forward_git_events<R: Runtime>(&self, app: &AppHandle<R>, engine: &Arc<Engine>) {
        let (mut events, weak) = (engine.subscribe_git(), Arc::downgrade(engine));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(status) => {
                        let Some(engine) = weak.upgrade() else { break };
                        let labels = app.state::<AppState>().labels_of(&engine);
                        for label in labels.iter().filter(|l| is_main(l) || is_git(l)) {
                            let _ = emit_to(&app, label, "git://changed", status.clone());
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }

    /// Sends every template change of `engine` as `templates://changed`
    /// (`TemplatesChanged`) to each window bound to it.
    fn forward_template_events<R: Runtime>(&self, app: &AppHandle<R>, engine: &Arc<Engine>) {
        let (mut events, weak) = (engine.subscribe_templates(), Arc::downgrade(engine));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(changed) => {
                        let Some(engine) = weak.upgrade() else { break };
                        for label in app.state::<AppState>().labels_of(&engine) {
                            let _ = emit_to(&app, &label, "templates://changed", changed.clone());
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }

    /// Fails with `window.tab_not_owned` when another window owns `tab`.
    pub(crate) fn check_owner(&self, label: &str, tab: &str) -> Result<(), ErrorInfo> {
        match lock(&self.windows.tabs).get(tab) {
            Some(t) if t.owner != label => Err(not_owned()),
            _ => Ok(()),
        }
    }

    /// Records a send of `request` in `tab` by `label` (who becomes the owner when the
    /// tab is new) and cancels the send it replaces; returns the send's number.
    pub(crate) fn start_send(
        &self,
        label: &str,
        tab: &str,
        request: Id,
        cancel: CancellationToken,
    ) -> Result<u64, ErrorInfo> {
        let number = {
            let mut sends = lock(&self.windows.sends);
            *sends += 1;
            *sends
        };
        let mut tabs = lock(&self.windows.tabs);
        let entry = tabs.entry(tab.to_owned()).or_insert_with(|| Tab {
            owner: label.to_owned(),
            request: None,
            sending: None,
            view: None,
        });
        if entry.owner != label {
            return Err(not_owned());
        }
        entry.request = Some(request);
        if let Some((_, previous)) = entry.sending.replace((number, cancel)) {
            previous.cancel();
        }
        Ok(number)
    }

    /// Ends send `number` of `tab`, keeping `view`; returns the tab's owner.
    pub(crate) fn end_send(
        &self,
        tab: &str,
        number: u64,
        view: Option<&ResponseView>,
    ) -> Option<String> {
        let mut tabs = lock(&self.windows.tabs);
        let entry = tabs.get_mut(tab)?;
        if entry.sending.as_ref().is_some_and(|(n, _)| *n == number) {
            entry.sending = None;
            if let Some(view) = view {
                entry.view = Some(view.clone());
            }
        }
        Some(entry.owner.clone())
    }

    /// Cancels the send running in `tab`; `false` when none is.
    pub(crate) fn cancel_send(&self, label: &str, tab: &str) -> Result<bool, ErrorInfo> {
        let mut tabs = lock(&self.windows.tabs);
        let Some(entry) = tabs.get_mut(tab) else {
            return Ok(false);
        };
        if entry.owner != label {
            return Err(not_owned());
        }
        Ok(entry.sending.take().map(|(_, c)| c.cancel()).is_some())
    }

    /// Reserves the run slot of `label` for run `id`; `run.busy` while a run of the
    /// window is running. The report of the last run stays until the new one completes.
    pub(crate) fn reserve_run(
        &self,
        label: &str,
        id: &str,
        cancel: CancellationToken,
    ) -> Result<(), ErrorInfo> {
        let mut runs = lock(&self.windows.runs);
        let slot = runs.entry(label.to_owned()).or_insert_with(|| RunSlot {
            id: String::new(),
            cancel: None,
            last: None,
        });
        if slot.cancel.is_some() {
            return Err(error_info(EngineError::RunBusy));
        }
        slot.id = id.to_owned();
        slot.cancel = Some(cancel);
        Ok(())
    }

    /// Ends run `id` of `label`, keeping `report` as the last one when given; `false`
    /// when the slot is gone (window released) or holds another run.
    pub(crate) fn end_run(&self, label: &str, id: &str, report: Option<RunReport>) -> bool {
        let mut runs = lock(&self.windows.runs);
        let Some(slot) = runs.get_mut(label).filter(|s| s.id == id) else {
            return false;
        };
        slot.cancel = None;
        if report.is_some() {
            slot.last = report;
        }
        true
    }

    /// Cancels the run of `label`; `false` when none runs.
    pub(crate) fn cancel_run(&self, label: &str) -> bool {
        let runs = lock(&self.windows.runs);
        let cancel = runs.get(label).and_then(|s| s.cancel.as_ref());
        cancel.map(CancellationToken::cancel).is_some()
    }

    /// The report of the last completed run of `label`; `run.no_report` without one.
    pub(crate) fn last_run(&self, label: &str) -> Result<RunReport, ErrorInfo> {
        let runs = lock(&self.windows.runs);
        let last = runs.get(label).and_then(|s| s.last.clone());
        last.ok_or_else(|| error_info(EngineError::RunNoReport))
    }

    /// Reserves the load slot of `label` for load `id`; `load.busy` while a load test of
    /// the window runs. The last report stays until the new one ends.
    pub(crate) fn reserve_load(
        &self,
        label: &str,
        id: &str,
        cancel: CancellationToken,
    ) -> Result<(), ErrorInfo> {
        let mut loads = lock(&self.windows.loads);
        let slot = loads.entry(label.to_owned()).or_default();
        if slot.running.is_some() {
            return Err(error_info(EngineError::LoadBusy));
        }
        slot.running = Some((id.to_owned(), cancel));
        Ok(())
    }

    /// Ends load `id` of `label`, keeping `report` as the last one when given; nothing
    /// when the slot is gone (window released) or holds another load.
    pub(crate) fn end_load(&self, label: &str, id: &str, report: Option<LoadReport>) {
        let mut loads = lock(&self.windows.loads);
        let Some(slot) =
            (loads.get_mut(label)).filter(|s| s.running.as_ref().is_some_and(|(r, _)| r == id))
        else {
            return;
        };
        slot.running = None;
        if report.is_some() {
            slot.last = report;
        }
    }

    /// Cancels the load test of `label`; `false` when none runs.
    pub(crate) fn cancel_load(&self, label: &str) -> bool {
        let loads = lock(&self.windows.loads);
        let running = loads.get(label).and_then(|s| s.running.as_ref());
        running.map(|(_, cancel)| cancel.cancel()).is_some()
    }

    /// The report of the last load test of `label`; `load.no_report` without one.
    pub(crate) fn last_load(&self, label: &str) -> Result<LoadReport, ErrorInfo> {
        let loads = lock(&self.windows.loads);
        let last = loads.get(label).and_then(|s| s.last.clone());
        last.ok_or_else(|| error_info(EngineError::LoadNoReport))
    }

    /// Forgets the response and the session of `tab` (the tab stays owned while a send
    /// runs in it).
    pub(crate) fn close_tab(&self, label: &str, tab: &str) -> Result<(), ErrorInfo> {
        {
            let mut tabs = lock(&self.windows.tabs);
            match tabs.get_mut(tab) {
                Some(t) if t.owner != label => return Err(not_owned()),
                Some(t) if t.sending.is_some() => t.view = None,
                _ => {
                    tabs.remove(tab);
                }
            }
        }
        if let Some(slot) = lock(&self.windows.sessions).remove(&(label.to_owned(), tab.to_owned()))
        {
            slot.cancel.cancel();
        }
        self.binding(label)?.0.forget_session(tab);
        Ok(())
    }

    /// `label` opened an example as view `view_id`: it owns the view.
    pub(crate) fn own_view(&self, label: &str, view_id: &str, view: &ResponseView) {
        let mut tabs = lock(&self.windows.tabs);
        let entry = tabs.entry(view_id.to_owned()).or_insert_with(|| Tab {
            owner: label.to_owned(),
            request: None,
            sending: None,
            view: None,
        });
        entry.view = Some(view.clone());
    }

    /// Cancels the assistant stream of `label` and drops its slot, then denies the
    /// permission question asked of it, drops its assistant conversations, cancels its
    /// run or load test, unbinds it, drops the responses of its tabs and, for a
    /// secondary window, its entry in `local.yaml`. A second call finds nothing to do.
    async fn release(&self, label: &str) -> Result<(), ErrorInfo> {
        self.end_assistant(label);
        if let Some(cancel) = lock(&self.windows.runs)
            .remove(label)
            .and_then(|s| s.cancel)
        {
            cancel.cancel();
        }
        if let Some((_, cancel)) = lock(&self.windows.loads)
            .remove(label)
            .and_then(|s| s.running)
        {
            cancel.cancel();
        }
        let Some(binding) = lock(&self.windows.bound).remove(label) else {
            return Ok(());
        };
        self.forget_sessions(label, &binding.engine);
        // No mock runs unseen: the last API Design window of an engine stops its mocks.
        if is_api_design(label)
            && !self
                .labels_of(&binding.engine)
                .iter()
                .any(|l| is_api_design(l))
            && let Some(mocks) = self.mocks_if_any(&binding.engine)
        {
            mocks.mock_stop_all(&binding.engine);
        }
        let owned: Vec<String> = {
            let mut tabs = lock(&self.windows.tabs);
            let owned: Vec<String> = tabs
                .iter()
                .filter(|(_, t)| t.owner == label)
                .map(|(id, _)| id.clone())
                .collect();
            for id in &owned {
                if let Some((_, cancel)) = tabs.remove(id).and_then(|t| t.sending) {
                    cancel.cancel();
                }
            }
            owned
        };
        for tab in &owned {
            binding.engine.close_response(tab);
        }
        if label == MAIN {
            return Ok(());
        }
        match binding.engine.remove_window_local(&binding.key).await {
            Ok(()) | Err(EngineError::NoWorkspace) => Ok(()),
            Err(e) => Err(error_info(e)),
        }
    }

    /// The page of window `label` started loading: its UI no longer answers events and
    /// its assistant work ends as on a close.
    pub fn page_loading(&self, label: &str) {
        if let Some(b) = lock(&self.windows.bound).get_mut(label) {
            b.booted = false;
        }
        self.end_assistant(label);
    }

    /// Cancels the assistant stream of `label` first, so its waiting tool call ends
    /// `cancelled` rather than `denied`, then denies its permission question and drops
    /// its conversations.
    fn end_assistant(&self, label: &str) {
        self.ai_streams.release(label);
        self.mcp_asks.release(label);
        if let Some(ai) = &self.ai {
            ai.forget_origin(label);
        }
    }

    /// Requests with unsaved edits that window `label` shows and no other window does;
    /// none when its UI is not loaded (nobody would answer the question).
    async fn unsaved_only_in(&self, label: &str) -> Vec<Id> {
        let (engine, windows) = {
            let bound = lock(&self.windows.bound);
            let Some(own) = bound.get(label).filter(|b| b.booted) else {
                return Vec::new();
            };
            let windows: Vec<(bool, String, Vec<WindowTab>)> = bound
                .iter()
                .filter(|(_, b)| Arc::ptr_eq(&b.engine, &own.engine))
                .map(|(l, b)| (l == label, b.key.clone(), b.initial.clone()))
                .collect();
            (Arc::clone(&own.engine), windows)
        };
        let mut dirty = engine.dirty_requests().await;
        if dirty.is_empty() {
            return dirty;
        }
        let (mut here, mut elsewhere) = (Vec::new(), Vec::new());
        for (own, key, initial) in windows {
            let saved = engine.window_local(&key).await.map(|l| l.tabs);
            let tabs = match saved {
                Ok(saved) if !saved.is_empty() => saved,
                _ => initial,
            };
            let shown = if own { &mut here } else { &mut elsewhere };
            shown.extend(tabs.into_iter().map(|t| t.request_id));
        }
        dirty.retain(|id| here.contains(id) && !elsewhere.contains(id));
        dirty
    }
}

fn binding(engine: Arc<Engine>, key: String) -> Binding {
    Binding {
        engine,
        key,
        initial: Vec::new(),
        booted: false,
    }
}

/// Sends `payload` as `event` to window `label` only.
pub(crate) fn emit_to<R: Runtime, S: serde::Serialize + Clone>(
    app: &AppHandle<R>,
    label: &str,
    event: &str,
    payload: S,
) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let _one = lock(&state.windows.emitting);
    app.emit_to(EventTarget::webview_window(label), event, payload)
}

/// Sends `payload` as `event` to every window.
pub(crate) fn emit<R: Runtime, S: serde::Serialize + Clone>(
    app: &AppHandle<R>,
    event: &str,
    payload: S,
) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let _one = lock(&state.windows.emitting);
    app.emit(event, payload)
}

/// Emits each event of the session of `tab` as `session://<tab>` to the tab's owner at
/// that moment (its last owner once the tab is closed); the closing event first marks
/// the session `ended` and drops its slot.
async fn forward_session<R: Runtime>(
    app: AppHandle<R>,
    mut owner: String,
    tab: String,
    ended: CancellationToken,
    mut events: mpsc::Receiver<SessionEvent>,
) {
    let name = format!("session://{tab}");
    while let Some(event) = events.recv().await {
        let state = app.state::<AppState>();
        if let Some(t) = lock(&state.windows.tabs).get(&tab) {
            owner.clone_from(&t.owner);
        }
        if matches!(event, SessionEvent::Closed { .. }) {
            // Only this session's slot has ended: a newer one's is live.
            ended.cancel();
            lock(&state.windows.sessions).retain(|(_, t), s| *t != tab || !s.ended.is_cancelled());
        }
        let _ = emit_to(&app, &owner, &name, event);
    }
}

/// The engine of the calling window.
pub(crate) fn engine<R: Runtime>(window: &WebviewWindow<R>) -> Result<Arc<Engine>, ErrorInfo> {
    Ok(window.state::<AppState>().binding(window.label())?.0)
}

/// The engine of the calling window and its mocks.
pub(crate) fn engine_mocks<R: Runtime>(
    window: &WebviewWindow<R>,
) -> Result<(Arc<Engine>, Arc<Mocks>), ErrorInfo> {
    let engine = engine(window)?;
    let mocks = (window.state::<AppState>()).mocks_of(window.app_handle(), &engine);
    Ok((engine, mocks))
}

/// The engine whose workspace the calling window acts on: for the Settings window, which
/// is bound to the engine without a workspace, the engine of the main window used last
/// (see `AppState::main_engine`); for any other window, its own.
pub(crate) fn workspace_engine<R: Runtime>(
    window: &WebviewWindow<R>,
) -> Result<Arc<Engine>, ErrorInfo> {
    let state = window.state::<AppState>();
    match window.label() {
        SETTINGS => state.main_engine(SETTINGS),
        label => Ok(state.binding(label)?.0),
    }
}

/// The engine of the calling window and its key in `local.yaml`.
pub(crate) fn engine_and_key<R: Runtime>(
    window: &WebviewWindow<R>,
) -> Result<(Arc<Engine>, String), ErrorInfo> {
    window.state::<AppState>().binding(window.label())
}

/// Saves the calling window's state to `local.yaml`; from then on the window shows
/// what it saved, not the tabs it was opened with.
pub(crate) async fn set_local<R: Runtime>(
    window: &WebviewWindow<R>,
    state: WindowLocalState,
) -> Result<(), ErrorInfo> {
    let (engine, key) = engine_and_key(window)?;
    engine
        .set_window_local(&key, state)
        .await
        .map_err(error_info)?;
    if let Some(b) = lock(&window.state::<AppState>().windows.bound).get_mut(window.label()) {
        b.initial.clear();
    }
    Ok(())
}

/// The engine of the calling window, which must own `tab` (when anyone does).
pub(crate) fn tab_engine<R: Runtime>(
    window: &WebviewWindow<R>,
    tab: &str,
) -> Result<Arc<Engine>, ErrorInfo> {
    crate::check_tab(tab)?;
    window
        .state::<AppState>()
        .check_owner(window.label(), tab)?;
    engine(window)
}

/// Opens `path` as the calling window's workspace and records it as recent. A live
/// root another window shows is joined as is (its drafts and undo stay, with the
/// warnings already reported when it loaded); otherwise reopening re-reads it from disk.
pub(crate) async fn open_workspace<R: Runtime>(
    window: &WebviewWindow<R>,
    path: &str,
) -> Result<sendrook_model::WorkspaceSnapshot, ErrorInfo> {
    let state = window.state::<AppState>();
    let label = window.label();
    state.opening_binding(label)?;
    let (engine, snapshot) = state
        .registry
        .open(Path::new(path))
        .await
        .map_err(error_info)?;
    let snapshot = match snapshot {
        Some(s) => s,
        None if state.shown_elsewhere(label, &engine) => sendrook_model::WorkspaceSnapshot {
            tree: engine.tree().await.map_err(error_info)?,
            warnings: Vec::new(),
        },
        None => engine
            .open_workspace(Path::new(path))
            .await
            .map_err(error_info)?,
    };
    state.idle.add_recent(path).map_err(error_info)?;
    state.bind(window.app_handle(), window.label(), engine)?;
    Ok(snapshot)
}

/// Creates the workspace folder `<name>` inside `parent` and makes it the calling window's.
pub(crate) async fn create_workspace<R: Runtime>(
    window: &WebviewWindow<R>,
    parent: &str,
    name: &str,
    template: sendrook_model::WorkspaceTemplate,
    options: sendrook_engine::CreateOptions,
) -> Result<sendrook_model::WorkspaceSnapshot, ErrorInfo> {
    let state = window.state::<AppState>();
    state.binding(window.label())?;
    let dir = sendrook_engine::new_workspace_dir(Path::new(parent), name).map_err(error_info)?;
    let registry = &state.registry;
    let (engine, snapshot) = registry
        .create(&dir, name.trim(), template, options)
        .await
        .map_err(error_info)?;
    state
        .idle
        .add_recent(&dir.to_string_lossy())
        .map_err(error_info)?;
    state.bind(window.app_handle(), window.label(), engine)?;
    Ok(snapshot)
}

/// A tab `source` hands over to the window being created, as transfer `id`.
struct Handover {
    id: Id,
    source: String,
    tab: WindowTab,
}

/// Binds a fresh label to `engine` and creates its hidden window. A `handover` is
/// registered first, so the new window finds it however early it boots.
fn spawn_window<R: Runtime>(
    app: &AppHandle<R>,
    engine: Arc<Engine>,
    initial: Vec<WindowTab>,
    handover: Option<Handover>,
) -> Result<String, ErrorInfo> {
    let id = Id::new();
    let (label, key) = (format!("workspace-{id}"), format!("w-{id}"));
    let state = app.state::<AppState>();
    state.forward_workspace_events(app, &engine);
    lock(&state.windows.bound).insert(
        label.clone(),
        Binding {
            initial,
            ..binding(engine, key)
        },
    );
    let transfer = handover.map(|h| {
        let now = Instant::now();
        let mut transfers = lock(&state.windows.transfers);
        transfers.retain(|_, t| now < t.deadline + TRANSFER_TIMEOUT);
        let transfer = Transfer {
            source: h.source,
            target: label.clone(),
            tab: h.tab,
            deadline: now + TRANSFER_TIMEOUT,
        };
        transfers.insert(h.id, transfer);
        h.id
    });
    match build_window(app, WindowSpec::main(&label)) {
        Ok(window) => {
            let _ = window.set_theme(appearance::native_theme(&state.idle.effective_mode()));
            Ok(label)
        }
        Err(e) => {
            if let Some(id) = transfer {
                lock(&state.windows.transfers).remove(&id);
            }
            lock(&state.windows.bound).remove(&label);
            Err(internal(e))
        }
    }
}

pub(crate) async fn open<R: Runtime>(
    window: &WebviewWindow<R>,
    target: WindowTarget,
) -> Result<WindowReceipt, ErrorInfo> {
    let app = window.app_handle();
    let state = window.state::<AppState>();
    let (engine, initial) = match target {
        WindowTarget::Workspace { path } => {
            let (engine, _) = state
                .registry
                .open(Path::new(&path))
                .await
                .map_err(error_info)?;
            state.idle.add_recent(&path).map_err(error_info)?;
            (engine, Vec::new())
        }
        WindowTarget::Request { request_id } => {
            let engine = engine(window)?;
            engine.request(request_id).await.map_err(error_info)?;
            let tab = WindowTab {
                tab_id: Id::new().to_string(),
                request_id,
                pinned: false,
                extra: Default::default(),
            };
            (engine, vec![tab])
        }
    };
    let label = spawn_window(app, engine, initial, None)?;
    Ok(WindowReceipt {
        label,
        transfer_id: None,
    })
}

/// Focuses the window showing the workspace at `path`; when none does, opens a new
/// workspace window on it and records it as recent.
pub(crate) async fn show_workspace<R: Runtime>(
    app: &AppHandle<R>,
    path: &str,
) -> Result<(), ErrorInfo> {
    let state = app.state::<AppState>();
    let registry = &state.registry;
    let (engine, _) = registry.open(Path::new(path)).await.map_err(error_info)?;
    let shown = state
        .mains_of(&engine)
        .into_iter()
        .find_map(|label| app.get_webview_window(&label));
    if let Some(window) = shown {
        return window.set_focus().map_err(internal);
    }
    state.idle.add_recent(path).map_err(error_info)?;
    spawn_window(app, engine, Vec::new(), None).map(drop)
}

/// Opens the settings window on `section`, bound to the engine without a workspace;
/// when it is open already, focuses it and sends it `settings://section`.
pub(crate) fn open_settings<R: Runtime>(
    app: &AppHandle<R>,
    section: Option<&str>,
) -> Result<(), ErrorInfo> {
    let Some(window) = app.get_webview_window(SETTINGS) else {
        return open_single(app, WindowSpec::settings(section));
    };
    window.set_focus().map_err(internal)?;
    if let Some(section) = section {
        let show = SettingsSection {
            section: section.into(),
        };
        emit_to(app, SETTINGS, "settings://section", show).map_err(internal)?;
    }
    Ok(())
}

/// Opens the workspaces window with `path` selected, bound to the engine without a
/// workspace; when it is open already, focuses it and sends it `workspaces://select`.
pub(crate) fn open_workspaces<R: Runtime>(
    app: &AppHandle<R>,
    path: Option<&str>,
) -> Result<(), ErrorInfo> {
    let Some(window) = app.get_webview_window(WORKSPACES) else {
        return open_single(app, WindowSpec::workspaces(path));
    };
    window.set_focus().map_err(internal)?;
    if let Some(path) = path {
        let select = WorkspacesSelect { path: path.into() };
        emit_to(app, WORKSPACES, "workspaces://select", select).map_err(internal)?;
    }
    Ok(())
}

/// Opens the runner window of the calling window's engine on `target` and returns its
/// label; when that engine has one already, focuses it and sends it `runner://target`.
pub(crate) fn open_runner<R: Runtime>(
    window: &WebviewWindow<R>,
    target: RunTarget,
) -> Result<String, ErrorInfo> {
    let (app, engine) = (window.app_handle(), engine(window)?);
    let state = window.state::<AppState>();
    let open = state
        .labels_of(&engine)
        .into_iter()
        .filter(|l| is_runner(l))
        .find_map(|l| app.get_webview_window(&l));
    if let Some(runner) = open {
        emit_to(app, runner.label(), "runner://target", target).map_err(internal)?;
        runner.set_focus().map_err(internal)?;
        return Ok(runner.label().to_owned());
    }
    let id = Id::new();
    let (label, key) = (format!("{RUNNER_PREFIX}{id}"), format!("r-{id}"));
    state.forward_workspace_events(app, &engine);
    lock(&state.windows.bound).insert(label.clone(), binding(engine, key));
    match build_window(app, WindowSpec::runner(&label, target)) {
        Ok(runner) => {
            let _ = runner.set_theme(appearance::native_theme(&state.idle.effective_mode()));
            Ok(label)
        }
        Err(e) => {
            lock(&state.windows.bound).remove(&label);
            Err(internal(e))
        }
    }
}

/// Opens the load test window of `engine` showing `open` and returns its label; when
/// that engine has one already, focuses it and sends it `loadtest://open`. An engine
/// without a workspace gets the error a run of it gets.
pub(crate) fn open_load_test<R: Runtime>(
    app: &AppHandle<R>,
    engine: Arc<Engine>,
    open: LoadTestOpen,
) -> Result<String, ErrorInfo> {
    let state = app.state::<AppState>();
    if Arc::ptr_eq(&engine, &state.idle) {
        return Err(error_info(EngineError::NoWorkspace));
    }
    let shown = state
        .labels_of(&engine)
        .into_iter()
        .filter(|l| is_load_test(l))
        .find_map(|l| app.get_webview_window(&l));
    if let Some(window) = shown {
        emit_to(app, window.label(), "loadtest://open", open).map_err(internal)?;
        window.set_focus().map_err(internal)?;
        return Ok(window.label().to_owned());
    }
    let id = Id::new();
    let (label, key) = (format!("{LOADTEST_PREFIX}{id}"), format!("l-{id}"));
    state.forward_workspace_events(app, &engine);
    lock(&state.windows.bound).insert(label.clone(), binding(engine, key));
    match build_window(app, WindowSpec::load_test(&label, &open)) {
        Ok(window) => {
            let _ = window.set_theme(appearance::native_theme(&state.idle.effective_mode()));
            Ok(label)
        }
        Err(e) => {
            lock(&state.windows.bound).remove(&label);
            Err(internal(e))
        }
    }
}

/// Opens the API Design window of `engine` on `open` and returns its label; when that
/// engine has one already, focuses it and sends it `apidesign://open`. An engine without
/// a workspace gets `engine.no_workspace`.
pub(crate) fn open_api_design<R: Runtime>(
    app: &AppHandle<R>,
    engine: Arc<Engine>,
    open: ApiDesignOpen,
) -> Result<String, ErrorInfo> {
    let state = app.state::<AppState>();
    if Arc::ptr_eq(&engine, &state.idle) {
        return Err(error_info(EngineError::NoWorkspace));
    }
    let shown = state
        .labels_of(&engine)
        .into_iter()
        .filter(|l| is_api_design(l))
        .find_map(|l| app.get_webview_window(&l));
    if let Some(window) = shown {
        emit_to(app, window.label(), "apidesign://open", open).map_err(internal)?;
        window.set_focus().map_err(internal)?;
        return Ok(window.label().to_owned());
    }
    let id = Id::new();
    let (label, key) = (format!("{APIDESIGN_PREFIX}{id}"), format!("a-{id}"));
    state.forward_workspace_events(app, &engine);
    lock(&state.windows.bound).insert(label.clone(), binding(engine, key));
    match build_window(app, WindowSpec::api_design(&label, &open)) {
        Ok(window) => {
            let _ = window.set_theme(appearance::native_theme(&state.idle.effective_mode()));
            Ok(label)
        }
        Err(e) => {
            lock(&state.windows.bound).remove(&label);
            Err(internal(e))
        }
    }
}

/// Opens the Git window of `engine` and returns its label; when that engine has one
/// already, focuses it. An engine without a workspace gets `engine.no_workspace`.
pub(crate) fn open_git<R: Runtime>(
    app: &AppHandle<R>,
    engine: Arc<Engine>,
) -> Result<String, ErrorInfo> {
    let state = app.state::<AppState>();
    if Arc::ptr_eq(&engine, &state.idle) {
        return Err(error_info(EngineError::NoWorkspace));
    }
    let shown = state
        .labels_of(&engine)
        .into_iter()
        .filter(|l| is_git(l))
        .find_map(|l| app.get_webview_window(&l));
    if let Some(window) = shown {
        window.set_focus().map_err(internal)?;
        return Ok(window.label().to_owned());
    }
    let id = Id::new();
    let (label, key) = (format!("{GIT_PREFIX}{id}"), format!("g-{id}"));
    state.forward_workspace_events(app, &engine);
    lock(&state.windows.bound).insert(label.clone(), binding(engine, key));
    match build_window(app, WindowSpec::git(&label)) {
        Ok(window) => {
            let _ = window.set_theme(appearance::native_theme(&state.idle.effective_mode()));
            Ok(label)
        }
        Err(e) => {
            lock(&state.windows.bound).remove(&label);
            Err(internal(e))
        }
    }
}

/// Opens the Extensions window on `item`, bound to the engine of the main window that
/// `window` is or, from another window, of the main window used last (the engine without
/// a workspace when there is none); when it is open already, rebinds it, sends it
/// `extensions://select` and focuses it.
pub(crate) async fn open_extensions<R: Runtime>(
    window: &WebviewWindow<R>,
    item: Option<String>,
) -> Result<(), ErrorInfo> {
    let (app, state) = (window.app_handle(), window.state::<AppState>());
    let engine = state.main_engine(window.label())?;
    let open = app.get_webview_window(EXTENSIONS);
    state.bind_extensions(app, Arc::clone(&engine));
    let Some(extensions) = open else {
        return match build_window(app, WindowSpec::extensions(item.as_deref())) {
            Ok(w) => {
                let _ = w.set_theme(appearance::native_theme(&state.idle.effective_mode()));
                Ok(())
            }
            Err(e) => {
                lock(&state.windows.bound).remove(EXTENSIONS);
                Err(internal(e))
            }
        };
    };
    let workspace = engine.tree().await.ok().map(|t| t.name);
    let select = ExtensionsSelect { item, workspace };
    emit_to(app, EXTENSIONS, "extensions://select", select).map_err(internal)?;
    extensions.set_focus().map_err(internal)
}

/// Shows `open` in the load test window of `engine`: an open one gets it as
/// `loadtest://open` and the focus; a new one also gets it as `loadtest://open`.
pub(crate) fn show_in_load_test<R: Runtime>(
    app: &AppHandle<R>,
    engine: Arc<Engine>,
    open: LoadTestOpen,
) -> Result<String, ErrorInfo> {
    let labels = app.state::<AppState>().labels_of(&engine);
    let shown = labels
        .iter()
        .any(|l| is_load_test(l) && app.get_webview_window(l).is_some());
    let label = open_load_test(app, engine, open.clone())?;
    if !shown {
        emit_to(app, &label, "loadtest://open", open).map_err(internal)?;
    }
    Ok(label)
}

/// Payload of `request://open`: the main window shows request `request_id`.
#[derive(Clone, serde::Serialize)]
struct RequestOpen {
    request_id: Id,
}

/// Sends `request://open` to the main window of the calling window's engine focused last
/// (any main window of that engine otherwise) and focuses it; `false` when none is open.
pub(crate) fn reveal_request<R: Runtime>(
    window: &WebviewWindow<R>,
    request_id: Id,
) -> Result<bool, ErrorInfo> {
    let (app, engine) = (window.app_handle(), engine(window)?);
    let state = window.state::<AppState>();
    let mains = state.mains_of(&engine);
    let last = state.windows.last_main();
    let Some(label) = last
        .filter(|l| mains.contains(l))
        .or_else(|| mains.into_iter().next())
    else {
        return Ok(false);
    };
    emit_to(app, &label, "request://open", RequestOpen { request_id }).map_err(internal)?;
    if let Some(main) = app.get_webview_window(&label) {
        main.set_focus().map_err(internal)?;
    }
    Ok(true)
}

/// Creates the one window `spec` describes, bound to the engine without a workspace.
fn open_single<R: Runtime>(app: &AppHandle<R>, spec: WindowSpec) -> Result<(), ErrorInfo> {
    let state = app.state::<AppState>();
    let label = spec.label.clone();
    lock(&state.windows.bound).insert(
        label.clone(),
        binding(Arc::clone(&state.idle), label.clone()),
    );
    match build_window(app, spec) {
        Ok(window) => {
            let _ = window.set_theme(appearance::native_theme(&state.idle.effective_mode()));
            Ok(())
        }
        Err(e) => {
            lock(&state.windows.bound).remove(&label);
            Err(internal(e))
        }
    }
}

pub(crate) async fn bootstrap<R: Runtime>(
    window: &WebviewWindow<R>,
) -> Result<WindowBootstrap, ErrorInfo> {
    let state = window.state::<AppState>();
    let (engine, window_key) = state.binding(window.label())?;
    let workspace = engine.tree().await.ok().map(|t| t.root);
    let mut local = match workspace {
        Some(_) => engine.window_local(&window_key).await.map_err(error_info)?,
        None => Default::default(),
    };
    let initial = lock(&state.windows.bound)
        .get_mut(window.label())
        .map(|b| {
            b.booted = true;
            b.initial.clone()
        })
        .unwrap_or_default();
    if local.tabs.is_empty() {
        local.tabs = initial;
        local.active_tab = local.tabs.first().map(|t| t.tab_id.clone());
    }
    let transfer_id = lock(&state.windows.transfers)
        .iter()
        .find(|(_, t)| t.target == window.label())
        .map(|(id, _)| *id);
    let startup_workspace = match workspace {
        None if window.label() == MAIN => state.registry.startup_workspace(),
        _ => None,
    };
    Ok(WindowBootstrap {
        label: window.label().to_owned(),
        window_key,
        workspace,
        tabs: local.tabs,
        active_tab: local.active_tab,
        secondary_tab: local.secondary_tab,
        settings: state.idle.user_settings_snapshot(),
        transfer_id,
        startup_workspace,
    })
}

/// The unsaved request (reopened from history) a detached tab shows: its name and the
/// collection or folder it would be saved to. Such a tab is not in `local.yaml`, so the
/// UI passes this to `window_detach` and the target receives it as the tab's `draft`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub(crate) struct TabDraft {
    pub name: String,
    pub parent: Option<Id>,
}

/// Reserves `tab_id` of the calling window for a new window, which takes it over in
/// `window_ready`; a tab with a send running cannot move. `draft` travels with a tab
/// showing an unsaved request.
pub(crate) async fn detach<R: Runtime>(
    window: &WebviewWindow<R>,
    tab_id: String,
    draft: Option<TabDraft>,
) -> Result<WindowReceipt, ErrorInfo> {
    crate::check_tab(&tab_id)?;
    let (app, label) = (window.app_handle(), window.label());
    let state = window.state::<AppState>();
    let (engine, key) = state.binding(label)?;
    let sent = {
        let tabs = lock(&state.windows.tabs);
        match tabs.get(&tab_id) {
            Some(t) if t.owner != label => return Err(not_owned()),
            Some(t) if t.sending.is_some() => return Err(transfer_failed()),
            Some(t) => Some(t.request),
            None => None,
        }
    };
    let live = (label.to_owned(), tab_id.clone());
    if lock(&state.windows.sessions).contains_key(&live) {
        return Err(transfer_failed());
    }
    let listed = match engine.window_local(&key).await {
        Ok(local) => local.tabs.into_iter().find(|t| t.tab_id == tab_id),
        Err(_) => None,
    };
    // The UI saves its tabs before detaching, so a listed tab carries its pin; one it
    // never saved was never pinned.
    let mut tab = match (listed, sent) {
        (Some(tab), _) => tab,
        (None, Some(Some(request_id))) => WindowTab {
            tab_id: tab_id.clone(),
            request_id,
            pinned: false,
            extra: Default::default(),
        },
        (None, Some(None)) => return Err(transfer_failed()),
        (None, None) => return Err(not_owned()),
    };
    if let Some(draft) = draft {
        let value = serde_json::to_value(draft).map_err(internal)?;
        tab.extra.insert("draft".to_owned(), value);
    }
    let id = Id::new();
    let handover = Handover {
        id,
        source: label.to_owned(),
        tab,
    };
    let target = spawn_window(app, engine, Vec::new(), Some(handover))?;
    tauri::async_runtime::spawn(expire(app.clone(), id, target.clone()));
    Ok(WindowReceipt {
        label: target,
        transfer_id: Some(id),
    })
}

/// Releases window `label` and destroys it, with the companion windows it leaves alone.
async fn discard<R: Runtime>(app: AppHandle<R>, label: String) {
    let companions = app.state::<AppState>().companions_left_by(&label);
    destroy(&app, &label).await;
    for companion in companions {
        close_companion(&app, companion).await;
    }
}

/// Closes window `label` left alone by the last main window of its engine: an API
/// Design window is asked first (`window://close-requested`, so its UI flushes and calls
/// `window_close`) and destroyed after [`FLUSH_TIMEOUT`] at the latest; the Extensions
/// window stays open, bound to the engine without a workspace and told so by
/// `extensions://select` with no item; any other closes at once.
async fn close_companion<R: Runtime>(app: &AppHandle<R>, label: String) {
    if label == EXTENSIONS {
        let state = app.state::<AppState>();
        state.bind_extensions(app, Arc::clone(&state.idle));
        let select = ExtensionsSelect {
            item: None,
            workspace: None,
        };
        let _ = emit_to(app, EXTENSIONS, "extensions://select", select);
        return;
    }
    if !is_api_design(&label) {
        destroy(app, &label).await;
        return;
    }
    let _ = emit_to(app, &label, "window://close-requested", Vec::<Id>::new());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FLUSH_TIMEOUT).await;
        destroy(&app, &label).await;
    });
}

/// Releases window `label` (cancelling its work) and destroys it.
async fn destroy<R: Runtime>(app: &AppHandle<R>, label: &str) {
    let _ = app.state::<AppState>().release(label).await;
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.destroy();
    }
}

/// Closes the target of transfer `id` when it was not ready in time.
async fn expire<R: Runtime>(app: AppHandle<R>, id: Id, target: String) {
    tokio::time::sleep(TRANSFER_TIMEOUT).await;
    let pending = lock(&app.state::<AppState>().windows.transfers).contains_key(&id);
    if pending {
        discard(app, target).await;
    }
}

/// Completes transfer `transfer_id` when the calling window is its target; a target
/// that cannot take the tab over (late, or the tab moved on) is closed.
pub(crate) fn ready<R: Runtime>(
    window: &WebviewWindow<R>,
    transfer_id: Option<Id>,
) -> Result<Option<TabTransfer>, ErrorInfo> {
    let Some(id) = transfer_id else {
        return Ok(None);
    };
    let label = window.label();
    let state = window.state::<AppState>();
    let transfer = {
        let mut transfers = lock(&state.windows.transfers);
        match transfers.get(&id) {
            Some(t) if t.target != label => return Err(transfer_failed()),
            Some(_) => transfers.remove(&id),
            None => None,
        }
    }
    .ok_or_else(transfer_failed)?;
    let failed = |e: ErrorInfo| {
        tauri::async_runtime::spawn(discard(window.app_handle().clone(), label.to_owned()));
        Err(e)
    };
    if Instant::now() >= transfer.deadline {
        return failed(error_info(EngineError::TransferExpired));
    }
    let response = {
        let mut tabs = lock(&state.windows.tabs);
        // The source opened a session in the tab after the detach: it stays there.
        let live = (transfer.source.clone(), transfer.tab.tab_id.clone());
        if lock(&state.windows.sessions).contains_key(&live) {
            return failed(transfer_failed());
        }
        match tabs.get_mut(&transfer.tab.tab_id) {
            Some(t) if t.owner != transfer.source || t.sending.is_some() => {
                return failed(transfer_failed());
            }
            Some(t) => {
                t.owner = label.to_owned();
                t.view.clone()
            }
            None => None,
        }
    };
    let detached = TabDetached {
        tab_id: transfer.tab.tab_id.clone(),
    };
    let _ = emit_to(
        window.app_handle(),
        &transfer.source,
        "window://detached",
        detached,
    );
    Ok(Some(TabTransfer {
        tab: transfer.tab,
        response,
    }))
}

/// Releases the calling window (its `local.yaml` entry is gone when this returns)
/// and destroys it.
pub(crate) async fn close<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), ErrorInfo> {
    let state = window.state::<AppState>();
    let companions = state.companions_left_by(window.label());
    let released = state.release(window.label()).await;
    window.destroy().map_err(internal)?;
    for companion in companions {
        close_companion(window.app_handle(), companion).await;
    }
    released
}

/// Window events of the app: a close request is held; the window's UI gets the
/// unsaved requests only it shows as `window://close-requested` (it calls
/// `window_close` once confirmed), otherwise the window closes. A destroyed window
/// is released.
pub(crate) fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &tauri::WindowEvent) {
    match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let (app, label) = (window.app_handle().clone(), window.label().to_owned());
            tauri::async_runtime::spawn(close_requested(app, label));
        }
        tauri::WindowEvent::Destroyed => {
            let state = window.state::<AppState>();
            let mut last = lock(&state.windows.last_focused);
            if last.as_deref() == Some(window.label()) {
                *last = None;
            }
            drop(last);
            lock(&state.windows.main_focus).retain(|l| l != window.label());
            let (app, label) = (window.app_handle().clone(), window.label().to_owned());
            tauri::async_runtime::spawn(async move {
                let _ = app.state::<AppState>().release(&label).await;
            });
        }
        tauri::WindowEvent::Focused(true) if is_main(window.label()) => {
            let state = window.state::<AppState>();
            let mut focus = lock(&state.windows.main_focus);
            focus.retain(|l| l != window.label());
            focus.push(window.label().to_owned());
            drop(focus);
            *lock(&state.windows.last_focused) = Some(window.label().to_owned());
        }
        tauri::WindowEvent::Focused(true) if is_load_test(window.label()) => {
            let state = window.state::<AppState>();
            *lock(&state.windows.last_focused) = Some(window.label().to_owned());
        }
        _ => {}
    }
}

/// Answers a close request of window `label`: an API Design window always gets
/// `window://close-requested` (no requests) and closes on its `window_close`, once its
/// editor is flushed; another window that shows unsaved requests no other window shows,
/// with its UI loaded, gets them as `window://close-requested`; otherwise the window
/// closes at once and every draft stays.
pub async fn close_requested<R: Runtime>(app: AppHandle<R>, label: String) {
    if is_api_design(&label) {
        let _ = emit_to(&app, &label, "window://close-requested", Vec::<Id>::new());
        return;
    }
    let unsaved = app.state::<AppState>().unsaved_only_in(&label).await;
    if unsaved.is_empty() {
        discard(app, label).await;
    } else {
        let _ = emit_to(&app, &label, "window://close-requested", unsaved);
    }
}
