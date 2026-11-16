//! Restorable deletes of the session.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use sendrook_model::{Example, ExampleBody, Id, UndoId};
use sendrook_workspace::{FileIndex, WorkspaceError};

use crate::EngineError;
use crate::ops::Removed;

/// Deletes kept restorable; older ones expire.
const CAPACITY: usize = 20;
/// Where deleted example bodies wait, under the workspace's local (git-ignored,
/// unwatched) directory, so moving them never crosses file systems.
const STASH_DIR: &str = ".sendrook/undo";

/// Process-wide, so a handle from a previous session never matches a new delete.
static NEXT_ID: AtomicU32 = AtomicU32::new(0);

/// A deleted example body moved aside from `home` to `at`; deleted with the undo
/// entry unless moved back first.
#[derive(Debug)]
pub(crate) struct Stash {
    at: PathBuf,
    home: PathBuf,
}

impl Drop for Stash {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.at);
    }
}

/// One delete: nodes in removal order, the examples of their requests and the
/// stashed example bodies.
#[derive(Debug)]
pub(crate) struct Deleted {
    pub(crate) nodes: Vec<Removed>,
    pub(crate) examples: Vec<Example>,
    pub(crate) stash: Vec<Stash>,
}

impl Deleted {
    /// (stashed, original) path of every stashed body.
    pub(crate) fn moves(&self) -> Vec<(PathBuf, PathBuf)> {
        self.stash
            .iter()
            .map(|s| (s.at.clone(), s.home.clone()))
            .collect()
    }
}

fn io_err(path: &Path, source: std::io::Error) -> EngineError {
    WorkspaceError::Io {
        path: path.to_path_buf(),
        source,
    }
    .into()
}

/// Moves the body sidecars of `examples` (the files `save` would delete with them)
/// out of the way; on error the ones already moved go back.
pub(crate) fn stash(
    root: &Path,
    index: &FileIndex,
    examples: &[Example],
) -> Result<Vec<Stash>, EngineError> {
    let dir = root.join(STASH_DIR);
    let mut out = vec![];
    for e in examples {
        let ExampleBody::File { path } = &e.response.body;
        let Some((_, body)) = sendrook_workspace::example_rel_paths(index, e) else {
            continue;
        };
        let home = root.join(&body);
        if Path::new(path) != body || !home.is_file() {
            continue;
        }
        let at = dir.join(format!("{}.body", Id::new()));
        let moved = fs::create_dir_all(&dir)
            .map_err(|err| io_err(&dir, err))
            .and_then(|()| fs::rename(&home, &at).map_err(|err| io_err(&home, err)));
        if let Err(err) = moved {
            unstash(&out);
            return Err(err);
        }
        out.push(Stash { at, home });
    }
    Ok(out)
}

/// Moves stashed bodies back home (best effort).
pub(crate) fn unstash(stash: &[Stash]) {
    for s in stash {
        let _ = fs::rename(&s.at, &s.home);
    }
}

/// Moves each `from` to `to`.
pub(crate) fn put_back(moves: &[(PathBuf, PathBuf)]) -> Result<(), EngineError> {
    for (from, to) in moves {
        fs::rename(from, to).map_err(|err| io_err(from, err))?;
    }
    Ok(())
}

/// Recent deletes, newest last.
#[derive(Debug, Default)]
pub(crate) struct UndoStack(VecDeque<(UndoId, Deleted)>);

impl UndoStack {
    /// Records one delete; drops the oldest beyond capacity.
    pub(crate) fn push(&mut self, deleted: Deleted) -> UndoId {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.0.push_back((id, deleted));
        if self.0.len() > CAPACITY {
            self.0.pop_front();
        }
        id
    }

    pub(crate) fn get(&self, id: UndoId) -> Option<&Deleted> {
        self.0.iter().find(|(u, _)| *u == id).map(|(_, d)| d)
    }

    pub(crate) fn remove(&mut self, id: UndoId) {
        self.0.retain(|(u, _)| *u != id);
    }
}
