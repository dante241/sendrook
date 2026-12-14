//! Restorable deletes and spec syncs of the session.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use sendrook_model::{
    Collection, Environment, Example, ExampleBody, Id, Request, UndoId, Workspace,
};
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

/// A copy at `at` of the body of `example` that lived at `home`; deleted with the
/// undo entry unless moved back first.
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

    /// The deleted example's id; once the example is back only its stashed body
    /// still names it, so a failed body move can be retried.
    pub(crate) fn example_id(&self) -> Option<Id> {
        self.examples
            .first()
            .map(|e| e.id)
            .or_else(|| self.stash.first().map(|s| s.example))
    }
}

fn io_err(path: &Path, source: std::io::Error) -> EngineError {
    WorkspaceError::Io {
        path: path.to_path_buf(),
        source,
    }
    .into()
}

/// Copies the body sidecars of `examples` (the files `save` drops with them) to
/// the undo store; on error the copies already made are removed.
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
        // Owned before the copy, so a partial copy is removed too.
        let stash = Stash {
            example: e.id,
            at,
            home,
        };
        fs::create_dir_all(&dir).map_err(|err| io_err(&dir, err))?;
        fs::copy(&stash.home, &stash.at).map_err(|err| io_err(&stash.home, err))?;
        out.push(stash);
    }
    Ok(out)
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

/// An environment as deleted: where it was, whether it was active, and the values
/// of its secret rows (store key, value), which the delete removed from the store.
#[derive(Debug)]
pub(crate) struct EnvDeleted {
    pub(crate) env: Environment,
    pub(crate) index: usize,
    pub(crate) active: bool,
    pub(crate) secrets: Vec<(String, String)>,
}

/// One spec sync commit: each changed request as it was and as the commit left it,
/// the requests it created, the collection's own fields (no items) before (`None`
/// = the commit created the collection) and after, and the delete it made.
#[derive(Debug, Clone)]
pub(crate) struct SyncUndo {
    pub(crate) before: Vec<Request>,
    pub(crate) after: Vec<Request>,
    pub(crate) created: Vec<Id>,
    pub(crate) collection_before: Option<Collection>,
    pub(crate) collection_after: Collection,
    pub(crate) delete_undo: Option<UndoId>,
}

/// One restorable change; each kind is restored by its own function.
#[derive(Debug)]
pub(crate) enum Entry {
    Items(Deleted),
    Example(Deleted),
    Environment(EnvDeleted),
    Sync(Box<SyncUndo>),
}

impl Entry {
    /// The files of a delete of items (`example` false) or of one example.
    pub(crate) fn files(&self, example: bool) -> Option<&Deleted> {
        match (self, example) {
            (Entry::Items(d), false) | (Entry::Example(d), true) => Some(d),
            _ => None,
        }
    }

    pub(crate) fn files_mut(&mut self, example: bool) -> Option<&mut Deleted> {
        match (self, example) {
            (Entry::Items(d), false) | (Entry::Example(d), true) => Some(d),
            _ => None,
        }
    }

    pub(crate) fn environment(&self) -> Option<&EnvDeleted> {
        match self {
            Entry::Environment(e) => Some(e),
            _ => None,
        }
    }

    pub(crate) fn sync(&self) -> Option<&SyncUndo> {
        match self {
            Entry::Sync(u) => Some(&**u),
            _ => None,
        }
    }
}

/// Recent deletes of every kind, newest last.
#[derive(Debug, Default)]
pub(crate) struct UndoStack(VecDeque<(UndoId, Entry)>);

impl UndoStack {
    /// Records one delete; drops the oldest beyond capacity.
    pub(crate) fn push(&mut self, entry: Entry) -> UndoId {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.0.push_back((id, entry));
        if self.0.len() > CAPACITY {
            self.0.pop_front();
        }
        id
    }

    pub(crate) fn get(&self, id: UndoId) -> Option<&Entry> {
        self.0.iter().find(|(u, _)| *u == id).map(|(_, e)| e)
    }

    pub(crate) fn get_mut(&mut self, id: UndoId) -> Option<&mut Entry> {
        self.0.iter_mut().find(|(u, _)| *u == id).map(|(_, e)| e)
    }

    pub(crate) fn remove(&mut self, id: UndoId) {
        self.0.retain(|(u, _)| *u != id);
    }
}
