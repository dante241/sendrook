//! Reloads running mocks when their spec or collection changes.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use sendrook_model::{MockSource, SpecChanged, WorkspaceEvent};
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::sync::{broadcast, mpsc};

use super::{MockState, Running, live, lock, source};
use crate::{Engine, Session, report};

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

/// Starts the reload task of `engine` unless it runs. The task holds the mocks and the
/// session only weakly, so dropping the engine ends it.
pub(crate) fn ensure(engine: &Engine) {
    let mut slot = lock(&engine.mocks.reload.signals);
    if slot.as_ref().is_some_and(|tx| !tx.is_closed()) {
        return;
    }
    let (tx, rx) = mpsc::unbounded_channel();
    *slot = Some(tx);
    engine.handle.spawn(run(
        Arc::downgrade(&engine.mocks),
        Arc::downgrade(&engine.session),
        engine.spec_events.subscribe(),
        engine.events.subscribe(),
        rx,
    ));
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
    session: Weak<tokio::sync::Mutex<Option<Session>>>,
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
        if !reload(&mocks, &session, &touched).await {
            return;
        }
    }
}

/// Rebuilds the tables of the running mocks `touched` affects on the blocking pool;
/// a failed build keeps the old table and records the error. `false` once the engine
/// is gone.
async fn reload(
    mocks: &Weak<MockState>,
    session: &Weak<tokio::sync::Mutex<Option<Session>>>,
    touched: &Touched,
) -> bool {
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
    let Some(session) = session.upgrade() else {
        return false;
    };
    let (ws, root) = match session.lock().await.as_ref() {
        Some(s) => (s.workspace.clone(), s.root.clone()),
        None => return true,
    };
    drop(session);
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
            Err(e) => *lock(&running.error) = Some(report::diagnostic(&e)),
        }
        if !running.stop.is_cancelled() {
            live::changed(&state, running.info());
        }
    }
    true
}

impl Engine {
    /// Signals that the engine wrote spec `path`.
    pub(crate) fn mock_spec_saved(&self, path: &str) {
        self.mock_signal(Signal::Spec(path.to_owned()));
    }

    /// Signals that the engine wrote the workspace.
    pub(crate) fn mock_workspace_written(&self) {
        self.mock_signal(Signal::Workspace);
    }

    /// Sends `signal` to the reload task, if one runs; never waits.
    fn mock_signal(&self, signal: Signal) {
        if let Some(tx) = lock(&self.mocks.reload.signals).as_ref() {
            let _ = tx.send(signal);
        }
    }
}
