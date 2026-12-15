//! Local mock servers of the workspace: start, stop and list them. Every mock listens
//! on `127.0.0.1` only.

mod examples;
mod live;
mod reload;
mod saved;
mod serve;
mod source;

use std::sync::{Arc, Mutex, PoisonError, RwLock};

use sendrook_model::{
    Diagnostic, Id, MOCK_LATENCY_MAX_MS, MockDef, MockEvent, MockInfo, MockKnobs,
};
use sendrook_spec::mock::MockTable;
use tokio::runtime::Handle;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::{CancellationToken, Engine, EngineError};

/// Mocks of one engine and their event channel.
pub(crate) struct MockState {
    /// In start order.
    pub(crate) running: Mutex<Vec<Arc<Running>>>,
    pub(crate) events: broadcast::Sender<MockEvent>,
    #[expect(dead_code, reason = "read once mocks reload")]
    pub(crate) reload: reload::Reload,
}

impl Default for MockState {
    fn default() -> Self {
        MockState {
            running: Mutex::default(),
            events: broadcast::channel(1024).0,
            reload: reload::Reload::default(),
        }
    }
}

impl MockState {
    /// Cancels every mock; their tasks close the listeners as they exit.
    fn stop_all(&self) {
        let all = std::mem::take(&mut *lock(&self.running));
        for running in all {
            running.stop.cancel();
            live::changed(self, running.stopped());
        }
    }
}

impl Drop for MockState {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `mock.invalid_knobs` unless `latency_ms ≤ 60000` and `error_rate` is in `[0, 100]`.
pub(crate) fn check_knobs(knobs: &MockKnobs) -> Result<(), EngineError> {
    if knobs.latency_ms > MOCK_LATENCY_MAX_MS {
        return Err(EngineError::MockInvalidKnobs {
            field: "latency_ms",
        });
    }
    if !(0.0..=100.0).contains(&knobs.error_rate) {
        return Err(EngineError::MockInvalidKnobs {
            field: "error_rate",
        });
    }
    Ok(())
}

fn not_running(running: &[Arc<Running>], id: Id) -> Result<(), EngineError> {
    if running.iter().any(|r| r.def.id == id) {
        return Err(EngineError::MockAlreadyRunning { id });
    }
    Ok(())
}

/// A started mock.
pub(crate) struct Running {
    pub(crate) def: MockDef,
    /// The bound port.
    pub(crate) port: u16,
    pub(crate) live: Arc<live::Live>,
    pub(crate) table: RwLock<Arc<MockTable>>,
    /// Why the last reload failed.
    pub(crate) error: Mutex<Option<Diagnostic>>,
    pub(crate) warnings: Mutex<Vec<Diagnostic>>,
    pub(crate) stop: CancellationToken,
    pub(crate) task: Mutex<Option<JoinHandle<()>>>,
}

impl Running {
    pub(crate) fn info(&self) -> MockInfo {
        let table = Arc::clone(&self.table.read().unwrap_or_else(PoisonError::into_inner));
        MockInfo {
            id: self.def.id,
            name: self.def.name.clone(),
            source: self.def.source.clone(),
            port: self.port,
            url: format!("http://127.0.0.1:{}", self.port),
            running: true,
            knobs: self.live.knobs(),
            operations: table.operations(),
            examples: table.examples(),
            error: self
                .error
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            warnings: self
                .warnings
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }

    fn stopped(&self) -> MockInfo {
        MockInfo {
            running: false,
            ..self.info()
        }
    }
}

impl Engine {
    /// Starts a mock of `def` on `127.0.0.1`.
    pub async fn mock_start(&self, def: MockDef) -> Result<MockInfo, EngineError> {
        check_knobs(&def.knobs)?;
        not_running(&lock(&self.mocks.running), def.id)?;
        let (workspace, root) = {
            let s = self.session().await?;
            (s.workspace.clone(), s.root.clone())
        };
        let built = def.clone();
        let (table, warnings) = self
            .blocking(move || source::build(&workspace, &root, &built))
            .await??;
        let bind_failed = |e: std::io::Error| EngineError::MockBindFailed {
            port: def.port,
            message: e.to_string(),
        };
        let listener = serve::bind(def.port)?;
        let port = listener.local_addr().map_err(bind_failed)?.port();
        let listener = {
            let _runtime = self.handle.enter();
            tokio::net::TcpListener::from_std(listener).map_err(bind_failed)?
        };
        let running = Arc::new(Running {
            live: Arc::new(live::Live::new(&def)),
            def,
            port,
            table: RwLock::new(Arc::new(table)),
            error: Mutex::default(),
            warnings: Mutex::new(warnings),
            stop: CancellationToken::new(),
            task: Mutex::default(),
        });
        {
            let mut all = lock(&self.mocks.running);
            not_running(&all, running.def.id)?;
            let task = serve::run(listener, Arc::clone(&running), self.mocks.events.clone());
            *lock(&running.task) = Some(self.handle.spawn(task));
            all.push(Arc::clone(&running));
        }
        reload::ensure(self);
        let info = running.info();
        live::changed(&self.mocks, info.clone());
        Ok(info)
    }

    /// [`Engine::mock_start`] for sync callers (CLI).
    pub fn mock_start_blocking(&self, def: MockDef) -> Result<MockInfo, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(Box::pin(self.mock_start(def)))
    }

    /// Stops mock `id`; `false` when it was not running.
    pub async fn mock_stop(&self, id: Id) -> Result<bool, EngineError> {
        let running = {
            let mut all = lock(&self.mocks.running);
            match all.iter().position(|r| r.def.id == id) {
                Some(i) => all.remove(i),
                None => return Ok(false),
            }
        };
        running.stop.cancel();
        let task = lock(&running.task).take();
        if let Some(task) = task {
            task.await
                .map_err(|e| EngineError::Internal(e.to_string()))?;
        }
        live::changed(&self.mocks, running.stopped());
        Ok(true)
    }

    /// Stops every mock of this engine.
    pub fn mock_stop_all(&self) {
        self.mocks.stop_all();
    }

    /// Running mocks, in start order.
    pub fn mock_list(&self) -> Vec<MockInfo> {
        lock(&self.mocks.running).iter().map(|r| r.info()).collect()
    }
}
