//! Debounced file watcher over a workspace directory.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify_debouncer_full::notify::event::{AccessKind, AccessMode};
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};

use crate::{LOCAL_DIR, WorkspaceError, io_err};

const DEBOUNCE: Duration = Duration::from_millis(200);
/// A burst of changes is merged into one batch while flushes keep arriving,
/// for at most this long, so a batch is never delayed past the 2 s budget.
const MAX_MERGE: Duration = Duration::from_secs(1);

/// Watching stops when this is dropped.
pub struct WatchHandle {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

/// Watches `root` recursively; each message is one batch of changed paths.
/// Paths under `.sendrook/` and temp files (`.tmp*`) are never reported.
pub fn watch(root: &Path) -> Result<(WatchHandle, Receiver<Vec<PathBuf>>), WorkspaceError> {
    let root = dunce::canonicalize(root).map_err(|e| io_err(root, e))?;
    let notify_err = |e| io_err(&root, io::Error::other(e));
    let (raw_tx, raw_rx) = mpsc::channel();
    let mut debouncer = new_debouncer(DEBOUNCE, None, raw_tx).map_err(notify_err)?;
    debouncer
        .watch(&root, RecursiveMode::Recursive)
        .map_err(notify_err)?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || forward(&root, &raw_rx, &tx));
    Ok((
        WatchHandle {
            _debouncer: debouncer,
        },
        rx,
    ))
}

/// The debouncer flushes per path, so one burst may arrive as several flushes
/// a tick apart: merge them until quiet. Ends when the debouncer is dropped.
fn forward(root: &Path, raw: &Receiver<DebounceEventResult>, tx: &Sender<Vec<PathBuf>>) {
    while let Ok(first) = raw.recv() {
        let mut batch = BTreeSet::new();
        add(root, first, &mut batch);
        let start = Instant::now();
        while start.elapsed() < MAX_MERGE {
            match raw.recv_timeout(DEBOUNCE) {
                Ok(more) => add(root, more, &mut batch),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        if !batch.is_empty() && tx.send(batch.into_iter().collect()).is_err() {
            return;
        }
    }
}

fn add(root: &Path, result: DebounceEventResult, batch: &mut BTreeSet<PathBuf>) {
    // Watcher errors carry no path to report; the next change is still seen.
    let Ok(events) = result else { return };
    for event in events {
        // Linux reports opening and reading a file: the reload reading the workspace would
        // otherwise raise another reload. Only closing after a write changes anything.
        if matches!(event.event.kind, EventKind::Access(kind) if kind != AccessKind::Close(AccessMode::Write))
        {
            continue;
        }
        let created = matches!(event.event.kind, EventKind::Create(_));
        for path in event.event.paths {
            if ignored(root, &path) {
                continue;
            }
            // A new directory's watch starts only after its create event: files written
            // into it before then raise no event of their own, so report what it holds.
            if created && path.is_dir() {
                files_under(root, &path, batch);
            }
            batch.insert(path);
        }
    }
}

fn files_under(root: &Path, dir: &Path, batch: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if ignored(root, &path) {
            continue;
        }
        // The entry's own type, so a symlinked directory is not followed (no loops).
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            files_under(root, &path, batch);
        } else {
            batch.insert(path);
        }
    }
}

/// The root itself (its own metadata changing) is not a workspace file.
fn ignored(root: &Path, path: &Path) -> bool {
    path == root
        || path
            .strip_prefix(root)
            .unwrap_or(path)
            .components()
            .any(|c| {
                let c = c.as_os_str().to_string_lossy();
                c == LOCAL_DIR || c.starts_with(".tmp")
            })
}
