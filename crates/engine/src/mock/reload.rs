//! Reloads running mocks when their spec or collection changes.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use sendrook_model::{MockSource, SpecChanged, WorkspaceEvent};
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::sync::{broadcast, mpsc};

use super::{MockState, Running, live, lock, source};
use crate::{Engine, OwnWrites, WeakEngine};

/// A change the engine made itself (the watcher skips those).
enum Signal {
    /// Spec file at this workspace path.
    Spec(String),
    /// Collections, requests or examples.
    Workspace,
}

/// The reload task of an engine: the sender of its signals while it runs.
#[derive(Default)]
pub(crate) struct Reload {
    signals: Mutex<Option<mpsc::UnboundedSender<Signal>>>,
}

/// Starts the reload task of `engine` unless it runs and makes the mocks hear of the
/// engine's own writes. The task holds the mocks and the engine only weakly, so
/// dropping the engine ends it.
pub(crate) fn ensure(engine: &Engine) {
    {
        let mut slot = lock(&engine.mocks.reload.signals);
        if slot.as_ref().is_some_and(|tx| !tx.is_closed()) {
            return;
        }
        let (tx, rx) = mpsc::unbounded_channel();
        *slot = Some(tx);
        engine.runtime_handle().spawn(run(
            Arc::downgrade(&engine.mocks),
            engine.downgrade(),
            engine.spec_events.subscribe(),
            engine.events.subscribe(),
            rx,
        ));
    }
    engine.set_own_writes(Some(Arc::clone(&engine.mocks) as Arc<dyn OwnWrites>));
}

/// What a batch of changes touches.
#[derive(Default)]
struct Touched {
    specs: BTreeSet<String>,
    /// Every mock: examples come from the workspace model.
    workspace: bool,
}

impl Touched {
    fn spec(&mut self, changed: Result<SpecChanged, RecvError>) {
        match changed {
            Ok(c) => {
                self.specs.insert(c.path);
            }
            Err(_) => self.workspace = true,
        }
    }

    fn signal(&mut self, signal: Signal) {
        match signal {
            Signal::Spec(path) => {
                self.specs.insert(path);
            }
            Signal::Workspace => self.workspace = true,
        }
    }

    fn affects(&self, source: &MockSource) -> bool {
        self.workspace || matches!(source, MockSource::Spec { path } if self.specs.contains(path))
    }
}

/// Rebuilds the affected mocks after each batch of changes until the engine is gone.
async fn run(
    mocks: Weak<MockState>,
    engine: WeakEngine,
    mut specs: broadcast::Receiver<SpecChanged>,
    mut events: broadcast::Receiver<WorkspaceEvent>,
    mut signals: mpsc::UnboundedReceiver<Signal>,
) {
    loop {
        let mut touched = Touched::default();
        tokio::select! {
            changed = specs.recv() => {
                if matches!(changed, Err(RecvError::Closed)) {
                    return;
                }
                touched.spec(changed);
            }
            event = events.recv() => {
                if matches!(event, Err(RecvError::Closed)) {
                    return;
                }
                touched.workspace = true;
            }
            signal = signals.recv() => match signal {
                Some(signal) => touched.signal(signal),
                None => return,
            },
        }
        // Everything already queued joins this batch.
        loop {
            match specs.try_recv() {
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
                Ok(c) => touched.spec(Ok(c)),
                Err(TryRecvError::Lagged(_)) => touched.workspace = true,
            }
        }
        while !matches!(
            events.try_recv(),
            Err(TryRecvError::Empty | TryRecvError::Closed)
        ) {
            touched.workspace = true;
        }
        while let Ok(signal) = signals.try_recv() {
            touched.signal(signal);
        }
        if !reload(&mocks, &engine, &touched).await {
            return;
        }
    }
}

/// Rebuilds the tables of the running mocks `touched` affects on the blocking pool;
/// a failed build keeps the old table and records the error. `false` once the engine
/// is gone.
async fn reload(mocks: &Weak<MockState>, engine: &WeakEngine, touched: &Touched) -> bool {
    let affected: Vec<Arc<Running>> = {
        let Some(state) = mocks.upgrade() else {
            return false;
        };
        let running = lock(&state.running);
        (running.iter())
            .filter(|r| touched.affects(&r.def.source))
            .cloned()
            .collect()
    };
    if affected.is_empty() {
        return true;
    }
    let (ws, root) = match engine.session_workspace().await {
        Some(Some(open)) => open,
        Some(None) => return true,
        None => return false,
    };
    let built = tokio::task::spawn_blocking(move || {
        (affected.into_iter())
            .map(|r| {
                let built = source::build(&ws, &root, &r.def);
                (r, built)
            })
            .collect::<Vec<_>>()
    })
    .await;
    let (Ok(built), Some(state)) = (built, mocks.upgrade()) else {
        return false;
    };
    for (running, built) in built {
        match built {
            Ok((table, warnings)) => {
                *running
                    .table
                    .write()
                    .unwrap_or_else(PoisonError::into_inner) = Arc::new(table);
                *lock(&running.warnings) = warnings;
                *lock(&running.error) = None;
            }
            Err(e) => *lock(&running.error) = Some(e.diagnostic()),
        }
        live::changed_while_running(&state, &running);
    }
    true
}

impl OwnWrites for MockState {
    fn spec_saved(&self, path: &str) {
        self.reload.signal(Signal::Spec(path.to_owned()));
    }

    fn workspace_written(&self) {
        self.reload.signal(Signal::Workspace);
    }
}

impl Reload {
    /// Sends `signal` to the reload task, if one runs; never waits.
    fn signal(&self, signal: Signal) {
        if let Some(tx) = lock(&self.signals).as_ref() {
            let _ = tx.send(signal);
        }
    }
}
