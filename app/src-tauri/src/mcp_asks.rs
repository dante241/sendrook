//! The ports the MCP server tools need from the app: the trusted workspaces among the
//! recent ones, opened through the registry, and the permission questions put to the
//! main windows.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use sendrook_engine::i18n::Translator;
use sendrook_engine::{CancellationToken, Engine, EngineError, WorkspaceRegistry};
use sendrook_mcp_server::{
    BoxFuture, Decision, MAX_PENDING_ASKS, PermissionAsk, PermissionAsker, Workspaces,
};
use sendrook_model::{Id, McpAsk, McpAskClosed};
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::{Semaphore, oneshot};

use crate::{AppState, windows};

/// The recent workspaces that are trusted, each opened through the app's registry.
pub(crate) struct AppWorkspaces {
    pub(crate) registry: Arc<WorkspaceRegistry>,
    pub(crate) idle: Arc<Engine>,
}

impl Workspaces for AppWorkspaces {
    fn trusted(&self) -> Vec<PathBuf> {
        let recent = self.idle.user_settings().recent_workspaces;
        let trusted = self.idle.trusted_roots(&recent);
        (recent.into_iter().zip(trusted))
            .filter_map(|(root, trusted)| trusted.then(|| PathBuf::from(root)))
            .collect()
    }

    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>> {
        let root = root.to_owned();
        Box::pin(async move { Ok(self.registry.open(&root).await?.0) })
    }
}

/// What the asker needs of the running app, whatever its runtime.
trait Surface: Send + Sync {
    /// The window to ask about the workspace at `root`: `origin` when it is a booted
    /// open main window, else the one the plain rule picks; `None` without a booted
    /// main window.
    fn target<'a>(
        &'a self,
        root: &'a Path,
        origin: Option<&'a str>,
    ) -> BoxFuture<'a, Option<String>>;
    /// Puts `ask` to window `label`, and to the system notifications when no window of
    /// the app has the focus.
    fn show(&self, label: &str, ask: &McpAsk);
    /// Tells window `label` that question `id` no longer waits for an answer.
    fn close(&self, label: &str, id: &str);
}

struct AppSurface<R: Runtime>(AppHandle<R>);

impl<R: Runtime> Surface for AppSurface<R> {
    fn target<'a>(
        &'a self,
        root: &'a Path,
        origin: Option<&'a str>,
    ) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            if let Some(label) = origin.filter(|l| windows::booted_main(&self.0, l)) {
                return Some(label.to_owned());
            }
            let registry = Arc::clone(&self.0.state::<AppState>().registry);
            let engine = registry.open(root).await.ok().map(|(engine, _)| engine);
            windows::ask_target(&self.0, engine.as_ref())
        })
    }

    fn show(&self, label: &str, ask: &McpAsk) {
        let _ = windows::emit_to(&self.0, label, "mcp-server://ask", ask.clone());
        if windows::any_focused(&self.0) {
            return;
        }
        let state = self.0.state::<AppState>();
        let Some(notifier) = state.monitors.notifier() else {
            return;
        };
        let tr = Translator::new(&state.idle.user_lang());
        let client = if ask.in_app {
            tr.message("assistant-agent-client", &BTreeMap::new())
        } else {
            ask.client.clone()
        };
        let args = BTreeMap::from([
            ("client".to_owned(), client),
            ("request".to_owned(), ask.request_name.clone()),
        ]);
        let title = tr.message("assistant-mcp-notify-title", &args);
        notifier.notify(&title, &tr.message("assistant-mcp-notify-body", &args));
    }

    fn close(&self, label: &str, id: &str) {
        let closed = McpAskClosed { id: id.to_owned() };
        let _ = windows::emit_to(&self.0, label, "mcp-server://ask-closed", closed);
    }
}

/// The question open now: its id, the window asked and where its answer goes.
struct Open {
    id: String,
    label: String,
    answer: Option<oneshot::Sender<bool>>,
}

/// Puts each permission question to one booted main window at a time and waits up to
/// `ask_timeout` for its answer; at most [`MAX_PENDING_ASKS`] wait behind the open one.
pub(crate) struct AppAsker {
    ask_timeout: Duration,
    /// The running app, attached at setup.
    surface: OnceLock<Box<dyn Surface>>,
    /// One question open at a time; the others wait their turn in arrival order.
    turn: Semaphore,
    /// Questions open or waiting.
    inside: Mutex<usize>,
    open: Mutex<Option<Open>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts a question out of [`AppAsker::inside`] however it ends.
struct Inside<'a>(&'a Mutex<usize>);

impl Drop for Inside<'_> {
    fn drop(&mut self) {
        *lock(self.0) -= 1;
    }
}

impl AppAsker {
    pub(crate) fn new(ask_timeout: Duration) -> Self {
        Self {
            ask_timeout,
            surface: OnceLock::new(),
            turn: Semaphore::new(1),
            inside: Mutex::new(0),
            open: Mutex::new(None),
        }
    }

    /// Asks the windows of `app` from now on.
    pub(crate) fn attach<R: Runtime>(&self, app: AppHandle<R>) {
        let _ = self.surface.set(Box::new(AppSurface(app)));
    }

    /// The answer of window `label` to question `id`; `mcp_server.not_found` when that
    /// window was not asked it.
    pub(crate) fn answer(&self, label: &str, id: &str, allow: bool) -> Result<(), EngineError> {
        match self.take_answer(|o| o.id == id && o.label == label) {
            Some(answer) => {
                let _ = answer.send(allow);
                Ok(())
            }
            None => Err(EngineError::McpServerNotFound { id: id.to_owned() }),
        }
    }

    /// Window `label` is gone: the question it was asked is denied.
    pub(crate) fn release(&self, label: &str) {
        if let Some(answer) = self.take_answer(|o| o.label == label) {
            let _ = answer.send(false);
        }
    }

    fn take_answer(&self, asked: impl Fn(&Open) -> bool) -> Option<oneshot::Sender<bool>> {
        let mut open = lock(&self.open);
        open.as_mut()
            .filter(|o| asked(o))
            .and_then(|o| o.answer.take())
    }

    /// The asker's own limit in whole seconds, rounded up.
    fn timeout_seconds(&self) -> u64 {
        let t = self.ask_timeout;
        t.as_secs() + u64::from(t.subsec_nanos() > 0)
    }

    async fn decide(&self, ask: PermissionAsk, cancel: CancellationToken) -> Decision {
        let Some(surface) = self.surface.get() else {
            return Decision::Unavailable;
        };
        let origin = ask.origin.as_deref();
        if surface.target(&ask.workspace, origin).await.is_none() {
            return Decision::Unavailable;
        }
        let _inside = {
            let mut inside = lock(&self.inside);
            if *inside > MAX_PENDING_ASKS {
                return Decision::Busy;
            }
            *inside += 1;
            Inside(&self.inside)
        };
        let turn = tokio::select! {
            turn = self.turn.acquire() => turn,
            () = cancel.cancelled() => return Decision::Deny,
        };
        let Ok(_turn) = turn else {
            return Decision::Unavailable;
        };
        let Some(label) = surface.target(&ask.workspace, origin).await else {
            return Decision::Unavailable;
        };
        let id = Id::new().to_string();
        let (answer, answered) = oneshot::channel();
        *lock(&self.open) = Some(Open {
            id: id.clone(),
            label: label.clone(),
            answer: Some(answer),
        });
        let in_app = ask.origin.is_some();
        let shown = McpAsk {
            id: id.clone(),
            client: ask.client,
            workspace: ask.workspace.to_string_lossy().into_owned(),
            request_name: ask.request_name,
            method: ask.method,
            kind: ask.kind,
            environment: ask.environment,
            snippet: ask.snippet,
            unsaved: ask.unsaved,
            in_app,
        };
        surface.show(&label, &shown);
        let decision = tokio::select! {
            allow = answered => match allow {
                Ok(true) => Decision::Allow,
                _ => Decision::Deny,
            },
            () = tokio::time::sleep(self.ask_timeout) => Decision::Timeout {
                seconds: self.timeout_seconds(),
            },
            () = cancel.cancelled() => Decision::Deny,
        };
        *lock(&self.open) = None;
        surface.close(&label, &id);
        decision
    }
}

impl PermissionAsker for AppAsker {
    fn ask(&self, ask: PermissionAsk, cancel: CancellationToken) -> BoxFuture<'_, Decision> {
        Box::pin(self.decide(ask, cancel))
    }
}
