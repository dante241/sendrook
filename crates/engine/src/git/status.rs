//! Source control status of the open workspace and its refresh loop.
//!
//! Each changed file is tied to the sidebar node its id belongs to, read from the
//! file itself and kept only when the loaded workspace has that id at that path:
//! a request or container its own file, an example (and its body) the request it
//! belongs to. Marks fold up the folders and collections above each changed file
//! under `collections/`, `Conflicted` over `Modified` over `New`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::thread;

use sendrook_git::Repo;
use sendrook_model::{GitFile, GitFileState, GitItemMark, GitMark, GitStatus, Id, from_yaml};
use sendrook_workspace::FileIndex;

use super::{GitState, cli};
use crate::{Engine, EngineError, EngineShared};

const COLLECTIONS: &str = "collections";
const REQ_EXT: &str = ".req.yaml";
const EXAMPLE_EXT: &str = ".example.yaml";
const BODY_EXT: &str = ".example.body";
const METAS: [&str; 2] = ["_folder.yaml", "_collection.yaml"];

impl Engine {
    /// Source control status of the open workspace: `repo` is `None` outside a
    /// repository, files and sidebar marks are relative to the workspace root.
    /// Subscribers get it too when it differs from the status sent before, so a
    /// later refresh compares against what was last read.
    pub async fn git_status(&self) -> Result<GitStatus, EngineError> {
        let git = Arc::clone(&self.git);
        let shared = Arc::clone(&self.shared);
        let status = self
            .blocking(move || git.read(&shared))
            .await?
            .ok_or(EngineError::NoWorkspace)??;
        self.git.send_if_changed(status.clone());
        Ok(status)
    }
}

impl GitState {
    /// Asks for the status to be read again and sent to subscribers when it changed.
    /// One read runs at a time; asks while it runs make one more read after it.
    pub(crate) fn request_refresh(self: &Arc<Self>) {
        {
            let mut r = self.refresh.lock().unwrap_or_else(PoisonError::into_inner);
            if r.running {
                r.pending = true;
                return;
            }
            r.running = true;
        }
        let git = Arc::clone(self);
        thread::spawn(move || {
            loop {
                // Nothing to read for once the engine is gone.
                if let Some(shared) = git.shared.upgrade()
                    && let Some(Ok(status)) = git.read(&shared)
                {
                    git.send_if_changed(status);
                }
                let mut r = git.refresh.lock().unwrap_or_else(PoisonError::into_inner);
                if !r.pending {
                    r.running = false;
                    return;
                }
                r.pending = false;
            }
        });
    }

    /// Sends `status` when it differs from the one sent before.
    fn send_if_changed(&self, status: GitStatus) {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if last.as_ref() != Some(&status) {
            *last = Some(status.clone());
            // No subscriber is not an error.
            let _ = self.events.send(status);
        }
    }

    /// The status of the open workspace; `None` without one. Blocking.
    fn read(&self, shared: &EngineShared) -> Option<Result<GitStatus, EngineError>> {
        let (root, index) = self
            .paths
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        let available = *self.available.get_or_init(|| cli(shared).available());
        Some(status(&root, &index, available))
    }
}

/// The status of the workspace at `root` loaded as `index`. Blocking.
fn status(root: &Path, index: &FileIndex, available: bool) -> Result<GitStatus, EngineError> {
    let Some(repo) = Repo::discover(root)? else {
        return Ok(GitStatus {
            available,
            repo: None,
            files: vec![],
            items: vec![],
        });
    };
    let (repo, mut files) = repo.status()?;
    let mut ids = Ids {
        root,
        index,
        dirs: HashMap::new(),
    };
    let mut marks = BTreeMap::new();
    for f in &mut files {
        f.item = ids.item(&f.path);
        if let Some(id) = f.item {
            fold(&mut marks, id, own_mark(f));
        }
        if !f.path.starts_with(&format!("{COLLECTIONS}/")) {
            continue;
        }
        // The node of a container's own file is that container, its parents are above.
        let own_dir = METAS.iter().any(|m| file_name(&f.path) == *m);
        let mut dir = parent(&f.path);
        if own_dir {
            dir = parent(dir);
        }
        // A file of no loaded node (deleted, or not a workspace file) changes its parents.
        let mark = match (f.item, &f.state) {
            (_, GitFileState::Conflicted) => GitMark::Conflicted,
            (Some(_), _) => own_mark(f),
            (None, _) => GitMark::Modified,
        };
        while dir.contains('/') {
            if let Some(id) = ids.container(dir) {
                fold(&mut marks, id, mark);
            }
            dir = parent(dir);
        }
    }
    Ok(GitStatus {
        available,
        repo: Some(repo),
        files,
        items: marks
            .into_iter()
            .map(|(id, mark)| GitItemMark { id, mark })
            .collect(),
    })
}

/// The mark `f` gives its own item: an example or body only changes its request.
fn own_mark(f: &GitFile) -> GitMark {
    match f.state {
        GitFileState::Conflicted => GitMark::Conflicted,
        GitFileState::New if !f.path.ends_with(EXAMPLE_EXT) && !f.path.ends_with(BODY_EXT) => {
            GitMark::New
        }
        _ => GitMark::Modified,
    }
}

/// Keeps the stronger of `mark` and the mark `id` has.
fn fold(marks: &mut BTreeMap<Id, GitMark>, id: Id, mark: GitMark) {
    let rank = |m: &GitMark| match m {
        GitMark::New => 0,
        GitMark::Modified => 1,
        GitMark::Conflicted => 2,
    };
    marks
        .entry(id)
        .and_modify(|m| {
            if rank(&mark) > rank(m) {
                *m = mark;
            }
        })
        .or_insert(mark);
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Ids of workspace files, read from disk and checked against the loaded index.
struct Ids<'a> {
    root: &'a Path,
    index: &'a FileIndex,
    /// Container id of each directory looked up.
    dirs: HashMap<String, Option<Id>>,
}

impl Ids<'_> {
    /// The sidebar node of the file at `path`, if the workspace loaded it.
    fn item(&self, path: &str) -> Option<Id> {
        if path.ends_with(REQ_EXT) || METAS.contains(&file_name(path)) {
            return self.own(path).map(|ids| ids.0);
        }
        let yaml = match path.strip_suffix(BODY_EXT) {
            Some(stem) => format!("{stem}{EXAMPLE_EXT}"),
            None if path.ends_with(EXAMPLE_EXT) => path.to_owned(),
            None => return None,
        };
        let (_, request) = self.own(&yaml)?;
        request.filter(|r| self.index.path(*r).is_some())
    }

    /// The folder or collection whose meta file is in `dir`.
    fn container(&mut self, dir: &str) -> Option<Id> {
        if let Some(id) = self.dirs.get(dir) {
            return *id;
        }
        let id = METAS
            .iter()
            .find_map(|m| self.own(&format!("{dir}/{m}")).map(|ids| ids.0));
        self.dirs.insert(dir.to_owned(), id);
        id
    }

    /// The id of the file at `path` (with the `request_id` it names) when the index
    /// has that id at that path; the ours side of a file with conflict markers.
    fn own(&self, path: &str) -> Option<(Id, Option<Id>)> {
        let text = std::fs::read_to_string(self.root.join(path)).ok()?;
        let text = sendrook_workspace::conflict::ours(&text).unwrap_or(text);
        let mut doc: serde_json::Value = from_yaml(&text).ok()?;
        let mut take = |key: &str| serde_json::from_value::<Id>(doc.get_mut(key)?.take()).ok();
        let (id, request) = (take("id")?, take("request_id"));
        (self.index.path(id)? == PathBuf::from(path).as_path()).then_some((id, request))
    }
}
