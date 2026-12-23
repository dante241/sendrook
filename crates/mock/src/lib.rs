//! Local mock servers of the workspace: start, stop and list them. Every mock listens
//! on `127.0.0.1` only.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod examples;
mod live;
mod reload;
pub mod report;
mod saved;
mod serve;
mod source;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use sendrook_model::{
    Diagnostic, Id, MOCK_LATENCY_MAX_MS, MockDef, MockEvent, MockInfo, MockKnobs,
};
use sendrook_spec::mock::MockTable;
use tokio::runtime::Handle;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use sendrook_engine::{CancellationToken, Engine, EngineError};

/// The mock servers of one engine. The composition root builds it with [`Mocks::new`]
/// and hands it to the engine with `Engine::set_own_writes`, so running mocks reload
/// on the engine's own writes.
pub struct Mocks {
    state: Arc<MockState>,
}

/// Mocks of one engine and their event channel.
pub(crate) struct MockState {
    /// In start order.
    pub(crate) running: Mutex<Vec<Arc<Running>>>,
    /// How many times `stop_all` ran; changed only under the `running` lock.
    stop_alls: AtomicU64,
    pub(crate) events: broadcast::Sender<MockEvent>,
    pub(crate) reload: reload::Reload,
}

impl Default for MockState {
    fn default() -> Self {
        MockState {
            running: Mutex::default(),
            stop_alls: AtomicU64::new(0),
            events: broadcast::channel(1024).0,
            reload: reload::Reload::default(),
        }
    }
}

impl MockState {
    /// Cancels every mock; their tasks close the listeners as they exit. A start still in
    /// flight does not add its mock.
    fn stop_all(&self) {
        let all = {
            let mut running = lock(&self.running);
            self.stop_alls.fetch_add(1, Ordering::Relaxed);
            std::mem::take(&mut *running)
        };
        for running in all {
            running.halt();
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

    /// Cancels the mock, then ends its traffic: a request answered after this sends no
    /// hit, and its connection is dropped unanswered.
    fn halt(&self) {
        self.stop.cancel();
        self.live.close();
    }
}

impl Mocks {
    /// No mock running yet.
    pub fn new() -> Arc<Mocks> {
        Arc::new(Mocks {
            state: Arc::default(),
        })
    }

    /// Starts a mock of `def` on `127.0.0.1`.
    pub async fn mock_start(&self, engine: &Engine, def: MockDef) -> Result<MockInfo, EngineError> {
        check_knobs(&def.knobs)?;
        let stop_alls = {
            let all = lock(&self.state.running);
            not_running(&all, def.id)?;
            self.state.stop_alls.load(Ordering::Relaxed)
        };
        let (workspace, root) = engine
            .session_workspace()
            .await
            .ok_or(EngineError::NoWorkspace)?;
        let built = def.clone();
        let (table, warnings) = engine
            .blocking(move || source::build(&workspace, &root, &built))
            .await??;
        let bind_failed = |e: std::io::Error| EngineError::MockBindFailed {
            port: def.port,
            message: e.to_string(),
        };
        let listener = serve::bind(def.port)?;
        let port = listener.local_addr().map_err(bind_failed)?.port();
        let handle = engine.runtime_handle();
        let listener = {
            let _runtime = handle.enter();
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
        let info = {
            let mut all = lock(&self.state.running);
            not_running(&all, running.def.id)?;
            if self.state.stop_alls.load(Ordering::Relaxed) != stop_alls {
                // `mock_stop_all` ran during the start (the last API Design window
                // closed): no mock runs unseen.
                return Ok(running.stopped());
            }
            let task = serve::run(listener, Arc::clone(&running), self.state.events.clone());
            *lock(&running.task) = Some(handle.spawn(task));
            all.push(Arc::clone(&running));
            // Sent under the lock, so a stop's `running: false` comes after it.
            let info = running.info();
            live::changed(&self.state, info.clone());
            info
        };
        reload::ensure(&self.state, engine);
        Ok(info)
    }

    /// [`Mocks::mock_start`] for sync callers (CLI).
    pub fn mock_start_blocking(
        &self,
        engine: &Engine,
        def: MockDef,
    ) -> Result<MockInfo, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        (engine.runtime_handle()).block_on(Box::pin(self.mock_start(engine, def)))
    }

    /// Stops mock `id`; `false` when it was not running.
    pub async fn mock_stop(&self, _engine: &Engine, id: Id) -> Result<bool, EngineError> {
        let running = {
            let mut all = lock(&self.state.running);
            match all.iter().position(|r| r.def.id == id) {
                Some(i) => all.remove(i),
                None => return Ok(false),
            }
        };
        running.halt();
        let task = lock(&running.task).take();
        let joined = match task {
            Some(task) => task.await.map_err(|e| EngineError::Internal(e.to_string())),
            None => Ok(()),
        };
        // Sent whatever the join gave: `sendrook mock` exits on this event.
        live::changed(&self.state, running.stopped());
        joined.map(|()| true)
    }

    /// Stops every mock of this engine.
    pub fn mock_stop_all(&self, _engine: &Engine) {
        self.state.stop_all();
    }

    /// Running mocks, in start order.
    pub fn mock_list(&self, _engine: &Engine) -> Vec<MockInfo> {
        lock(&self.state.running).iter().map(|r| r.info()).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sendrook_model::{Id, MockDef, MockEvent, MockKnobs, MockSource, WorkspaceTemplate};

    use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};

    use crate::Mocks;

    const SPEC: &str = "openapi: 3.0.3\ninfo: {title: T, version: '1'}\npaths: {}\n";

    // `sendrook mock` waits for this event to exit on Ctrl-C.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_stop_still_sends_changed_false() {
        let (tmp, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = dunce::canonicalize(tmp.path()).unwrap().join("ws");
        let options = SharedOptions {
            settings_path: Some(data.path().join("settings.json")),
            data_dir: Some(data.path().to_path_buf()),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        };
        let engine = Engine::with_shared(EngineShared::new(options).unwrap());
        (engine.create_workspace(&root, "ws", WorkspaceTemplate::Empty))
            .await
            .unwrap();
        std::fs::create_dir_all(root.join("specs")).unwrap();
        std::fs::write(root.join("specs/api.yaml"), SPEC).unwrap();
        let def = MockDef {
            id: Id::new(),
            name: "m".into(),
            source: MockSource::Spec {
                path: "specs/api.yaml".into(),
            },
            port: 0,
            knobs: MockKnobs::default(),
            seed: None,
            collection: None,
        };
        let mocks = Mocks::new();
        let id = Box::pin(mocks.mock_start(&engine, def)).await.unwrap().id;
        // The serve task ends in a `JoinError`; the replaced one ends on the cancel.
        let failing = engine.runtime_handle().spawn(std::future::pending::<()>());
        failing.abort();
        let running = Arc::clone(&super::lock(&mocks.state.running)[0]);
        drop(super::lock(&running.task).replace(failing));
        let mut events = mocks.subscribe_mocks();
        let err = Box::pin(mocks.mock_stop(&engine, id)).await.unwrap_err();
        assert!(matches!(err, EngineError::Internal(_)), "{err:?}");
        let event = events.try_recv().unwrap();
        assert!(
            matches!(&event, MockEvent::Changed { info } if info.id == id && !info.running),
            "{event:?}"
        );
    }
}
