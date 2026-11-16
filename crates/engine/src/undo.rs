//! Restorable deletes of the session.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use sendrook_model::{Example, ExampleBody, Id, UndoId, Workspace};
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

/// The body of `example` moved aside from `home` to `at`; deleted with the undo
/// entry unless moved back first.
#[derive(Debug)]
pub(crate) struct Stash {
    example: Id,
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
    /// (stashed, destination) path of every stashed body: where `ws`, saved under
    /// `root` with the examples back, points the example's body, else its old home.
    pub(crate) fn moves(&self, root: &Path, ws: &Workspace) -> Vec<(PathBuf, PathBuf)> {
        self.stash
            .iter()
            .map(|s| {
                let to = match ws.examples.get(&s.example).map(|e| &e.response.body) {
                    Some(ExampleBody::File { path }) => root.join(path),
                    None => s.home.clone(),
                };
                (s.at.clone(), to)
            })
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
        let Some((_, body)) = sendrook_workspace::example_rel_paths(root, index, e) else {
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
        out.push(Stash {
            example: e.id,
            at,
            home,
        });
    }
    Ok(out)
}

/// Moves stashed bodies back home (best effort).
pub(crate) fn unstash(stash: &[Stash]) {
    for s in stash {
        let _ = fs::rename(&s.at, &s.home);
    }
}

/// Moves each `from` to `to`, creating the directory of `to` first: the delete
/// may have removed it with the last file it held. A body already moved by an
/// earlier, interrupted call is skipped, so a failed call can be retried.
pub(crate) fn put_back(moves: &[(PathBuf, PathBuf)]) -> Result<(), EngineError> {
    for (from, to) in moves {
        if !from.exists() && to.exists() {
            continue;
        }
        if let Some(d) = to.parent() {
            fs::create_dir_all(d).map_err(|err| io_err(d, err))?;
        }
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

    pub(crate) fn get_mut(&mut self, id: UndoId) -> Option<&mut Deleted> {
        self.0.iter_mut().find(|(u, _)| *u == id).map(|(_, d)| d)
    }

    pub(crate) fn remove(&mut self, id: UndoId) {
        self.0.retain(|(u, _)| *u != id);
    }
}
