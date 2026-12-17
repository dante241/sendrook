//! The server as the app runs it: settings → listener lifecycle, status, the access
//! token and the in-memory activity log.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use sendrook_engine::EngineError;
use sendrook_mcp::server::{Dispatcher, ServerInfo, Tools};
use sendrook_model::{
    MCP_SERVER_DEFAULT_PORT, McpActivity, McpServerSettings, McpServerState, McpServerStatus,
};
use sendrook_storage::SecretStore;
use tokio::sync::{Notify, broadcast};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::listen::{self, Gate};
use crate::token::{ensure_token, new_token, read_token, session_id};
use crate::{ACTIVITY_MAX, CLIENT_SEEN_MS, PORT_MIN};

/// How long a client stays the status client after its last call.
const CLIENT_SEEN: Duration = Duration::from_millis(CLIENT_SEEN_MS);

/// The last [`ACTIVITY_MAX`] tool calls, newest last; never written to disk.
pub struct Activity {
    log: Mutex<Log>,
    tx: broadcast::Sender<McpActivity>,
}

struct Log {
    entries: VecDeque<McpActivity>,
    last_seq: u64,
}

impl Default for Activity {
    fn default() -> Self {
        Self::new()
    }
}

impl Activity {
    pub fn new() -> Self {
        Self {
            log: Mutex::new(Log {
                entries: VecDeque::with_capacity(ACTIVITY_MAX),
                last_seq: 0,
            }),
            tx: broadcast::channel(ACTIVITY_MAX).0,
        }
    }

    /// Appends `entry` with the next sequence number and tells the subscribers.
    pub fn record(&self, mut entry: McpActivity) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.last_seq += 1;
        entry.seq = log.last_seq;
        if log.entries.len() == ACTIVITY_MAX {
            log.entries.pop_front();
        }
        log.entries.push_back(entry.clone());
        // Sent under the lock so subscribers see the entries in `seq` order.
        let _ = self.tx.send(entry);
    }

    pub fn list(&self) -> Vec<McpActivity> {
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.entries.iter().cloned().collect()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<McpActivity> {
        self.tx.subscribe()
    }
}

/// What the server tells the app as it happens.
#[derive(Debug, Clone, PartialEq)]
pub enum McpServerEvent {
    Status(McpServerStatus),
    Activity(McpActivity),
}

/// State the listener and the client-expiry task share with the server.
struct Shared {
    view: Mutex<View>,
    events: broadcast::Sender<McpServerEvent>,
    token: Arc<RwLock<String>>,
    /// Wakes the client-expiry task when a client is seen.
    seen_wake: Notify,
}

struct View {
    status: McpServerStatus,
    /// When the status client last made an authenticated call.
    seen: Option<Instant>,
}

impl View {
    fn stale(&self) -> bool {
        self.seen.is_some_and(|at| at.elapsed() >= CLIENT_SEEN)
    }

    fn current(&self) -> McpServerStatus {
        let mut status = self.status.clone();
        if self.stale() {
            status.client = None;
        }
        status
    }
}

impl Shared {
    fn status(&self) -> McpServerStatus {
        self.view
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .current()
    }

    /// Changes the view; a changed status goes out as one `Status` event.
    fn update(&self, change: impl FnOnce(&mut View)) {
        let mut view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        let before = view.status.clone();
        change(&mut view);
        if view.status != before {
            let _ = self
                .events
                .send(McpServerEvent::Status(view.status.clone()));
        }
    }

    /// Sets the status of a listener that is not running.
    fn set_stopped(&self, state: McpServerState, port: u16, error: Option<EngineError>) {
        self.update(|view| {
            view.status = McpServerStatus {
                state,
                port,
                addr: None,
                client: None,
                error: error.map(|e| e.diagnostic()),
            };
            view.seen = None;
        });
    }

    fn client_seen(&self, client: &str) {
        self.update(|view| {
            view.seen = Some(Instant::now());
            if view.status.client.as_deref() != Some(client) {
                view.status.client = Some(client.to_owned());
            }
        });
        self.seen_wake.notify_one();
    }

    /// When the status client expires, if there is one.
    fn expiry(&self) -> Option<Instant> {
        let view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        view.seen.map(|at| at + CLIENT_SEEN)
    }

    fn expire_client(&self) {
        self.update(|view| {
            if view.stale() {
                view.status.client = None;
                view.seen = None;
            }
        });
    }
}

/// Clears the status client once it stays silent for [`CLIENT_SEEN_MS`].
async fn expire_clients(shared: Arc<Shared>, cancel: CancellationToken) {
    loop {
        let expiry = shared.expiry();
        tokio::select! {
            () = cancel.cancelled() => return,
            () = shared.seen_wake.notified() => {}
            () = async {
                match expiry {
                    Some(at) => tokio::time::sleep_until(at).await,
                    None => std::future::pending().await,
                }
            } => shared.expire_client(),
        }
    }
}

/// Passes every activity entry on as an event of the server.
async fn forward_activity(
    mut entries: broadcast::Receiver<McpActivity>,
    events: broadcast::Sender<McpServerEvent>,
) {
    loop {
        match entries.recv().await {
            Ok(entry) => {
                let _ = events.send(McpServerEvent::Activity(entry));
            }
            Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

/// A listener that is up.
struct Running {
    /// Settings port and override it was started with.
    key: (u16, Option<u16>),
    cancel: CancellationToken,
    accept: JoinHandle<()>,
}

/// The local MCP server: starts, restarts and stops its listener as the settings change.
pub struct McpServer {
    secrets: Arc<dyn SecretStore>,
    activity: Arc<Activity>,
    dispatcher: Arc<Dispatcher>,
    shared: Arc<Shared>,
    running: tokio::sync::Mutex<Option<Running>>,
    forward: Mutex<Option<JoinHandle<()>>>,
}

impl McpServer {
    pub fn new(
        tools: Arc<dyn Tools>,
        secrets: Arc<dyn SecretStore>,
        activity: Arc<Activity>,
    ) -> Arc<Self> {
        let info = ServerInfo {
            name: "sendrook".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            instructions: None,
        };
        let server = Arc::new(Self {
            secrets,
            activity,
            dispatcher: Arc::new(Dispatcher::new(tools, info, Box::new(session_id))),
            shared: Arc::new(Shared {
                view: Mutex::new(View {
                    status: McpServerStatus {
                        state: McpServerState::Off,
                        port: MCP_SERVER_DEFAULT_PORT,
                        addr: None,
                        client: None,
                        error: None,
                    },
                    seen: None,
                }),
                events: broadcast::channel(ACTIVITY_MAX).0,
                token: Arc::default(),
                seen_wake: Notify::new(),
            }),
            running: tokio::sync::Mutex::new(None),
            forward: Mutex::new(None),
        });
        server.forward_activity();
        server
    }

    /// Starts passing activity entries on as events once a runtime is there.
    fn forward_activity(&self) {
        let mut forward = self.forward.lock().unwrap_or_else(PoisonError::into_inner);
        if forward.is_none()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let entries = self.activity.subscribe();
            let events = self.shared.events.clone();
            *forward = Some(runtime.spawn(forward_activity(entries, events)));
        }
    }

    /// Starts, restarts or stops the listener to match `settings`; `port_override`
    /// replaces the settings port.
    pub async fn apply(
        &self,
        settings: &McpServerSettings,
        port_override: Option<u16>,
    ) -> McpServerStatus {
        self.forward_activity();
        let mut running = self.running.lock().await;
        if !settings.enabled {
            halt(&mut running).await;
            self.shared
                .set_stopped(McpServerState::Off, settings.port, None);
            return self.status();
        }
        let key = (settings.port, port_override);
        if running.as_ref().is_some_and(|r| r.key == key) {
            return self.status();
        }
        halt(&mut running).await;
        match self.start(settings.port, port_override).await {
            Ok((started, addr)) => {
                *running = Some(started);
                self.shared.update(|view| {
                    view.status = McpServerStatus {
                        state: McpServerState::Running,
                        port: settings.port,
                        addr: Some(addr),
                        client: None,
                        error: None,
                    };
                    view.seen = None;
                });
            }
            Err(e) => self
                .shared
                .set_stopped(McpServerState::Error, settings.port, Some(e)),
        }
        self.status()
    }

    /// Token, port check, bind, then the accept and client-expiry tasks.
    async fn start(
        &self,
        settings_port: u16,
        port_override: Option<u16>,
    ) -> Result<(Running, String), EngineError> {
        let token = ensure_token(self.secrets.as_ref()).await?;
        let port = match port_override {
            Some(port) => port,
            None if settings_port >= PORT_MIN => settings_port,
            None => {
                return Err(EngineError::McpServerPortInvalid {
                    port: settings_port,
                });
            }
        };
        *self
            .shared
            .token
            .write()
            .unwrap_or_else(PoisonError::into_inner) = token;
        let listener = listen::bind(port)?;
        let addr = listener
            .local_addr()
            .map_err(|e| EngineError::McpServerBindFailed {
                port,
                reason: e.to_string(),
            })?;
        let shared = Arc::clone(&self.shared);
        let gate = Arc::new(Gate {
            dispatcher: Arc::clone(&self.dispatcher),
            token: Arc::clone(&self.shared.token),
            seen: Box::new(move |client| shared.client_seen(client)),
        });
        let cancel = CancellationToken::new();
        let accept = tokio::spawn(listen::serve(listener, gate, cancel.clone()));
        tokio::spawn(expire_clients(Arc::clone(&self.shared), cancel.clone()));
        let running = Running {
            key: (settings_port, port_override),
            cancel,
            accept,
        };
        Ok((running, addr.to_string()))
    }

    /// Stops the listener and returns once its accept task has ended.
    pub async fn stop(&self) {
        let mut running = self.running.lock().await;
        halt(&mut running).await;
        let port = self.status().port;
        self.shared.set_stopped(McpServerState::Off, port, None);
    }

    pub fn status(&self) -> McpServerStatus {
        self.shared.status()
    }

    pub fn activity(&self) -> Vec<McpActivity> {
        self.activity.list()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<McpServerEvent> {
        self.shared.events.subscribe()
    }

    /// The access token clients send as Bearer.
    pub async fn token(&self) -> Result<String, EngineError> {
        read_token(self.secrets.as_ref()).await
    }

    /// Replaces the access token; clients holding the old one are rejected.
    pub async fn reset_token(&self) -> Result<String, EngineError> {
        let token = new_token(self.secrets.as_ref()).await?;
        self.shared
            .token
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clone_from(&token);
        Ok(token)
    }
}

/// Stops `running`, if any, and waits for its accept task to end.
async fn halt(running: &mut Option<Running>) {
    if let Some(running) = running.take() {
        running.cancel.cancel();
        let _ = running.accept.await;
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        if let Some(running) = self.running.get_mut().take() {
            running.cancel.cancel();
        }
        let forward = self
            .forward
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(task) = forward.take() {
            task.abort();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
