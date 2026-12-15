//! Branches, commits, diffs and conflict stages, read with `gix`.

use gix::bstr::{BStr, ByteSlice};
use gix::index::entry::Stage;
use sendrook_model::{GitBranch, GitCommit, GitDiff};

use crate::{GitError, Repo};

/// The three stages of a conflicted file: `None` where a side has no such file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictBlobs {
    pub base: Option<Vec<u8>>,
    pub ours: Option<Vec<u8>>,
    pub theirs: Option<Vec<u8>>,
}

impl Repo {
    /// Local branches, each with its upstream distance.
    pub fn branches(&self) -> Result<Vec<GitBranch>, GitError> {
        let repo = self.open()?;
        let current = repo.head_name().map_err(GitError::read)?;
        let refs = repo.references().map_err(GitError::read)?;
        let mut out = Vec::new();
        for r in refs.local_branches().map_err(GitError::read)? {
            let mut r = r.map_err(GitError::read)?;
            let name = r.name().to_owned();
            let id = r.peel_to_id().map_err(GitError::read)?.detach();
            let tracking = repo
                .branch_remote_tracking_ref_name(name.as_ref(), gix::remote::Direction::Fetch)
                .transpose()
                .map_err(GitError::read)?;
            let upstream_id = match &tracking {
                Some(t) => repo
                    .try_find_reference(t.as_ref())
                    .map_err(GitError::read)?
                    .map(|mut u| u.peel_to_id().map(gix::Id::detach))
                    .transpose()
                    .map_err(GitError::read)?,
                None => None,
            };
            let (ahead, behind) = match upstream_id {
                Some(up) => self.ahead_behind(id, up)?,
                None => (0, 0),
            };
            out.push(GitBranch {
                name: name.shorten().to_str_lossy().into_owned(),
                current: current.as_ref() == Some(&name),
                upstream: tracking.map(|t| t.shorten().to_str_lossy().into_owned()),
                ahead,
                behind,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// The last `limit` commits of `HEAD`, newest first; `mine` when the author
    /// email is `me`.
    pub fn log(&self, limit: usize, me: Option<&str>) -> Result<Vec<GitCommit>, GitError> {
        let repo = self.open()?;
        let head = repo.head().map_err(GitError::read)?;
        let Some(tip) = head.id() else {
            return Ok(Vec::new());
        };
        let walk = repo
            .rev_walk([tip])
            .sorting(gix::revision::walk::Sorting::ByCommitTime(
                Default::default(),
            ))
            .all()
            .map_err(GitError::read)?;
        let mut out = Vec::new();
        for info in walk.take(limit) {
            let commit = info
                .map_err(GitError::read)?
                .object()
                .map_err(GitError::read)?;
            let author = commit.author().map_err(GitError::read)?;
            let time = author.time().map_err(GitError::read)?;
            let id = commit.id.to_string();
            out.push(GitCommit {
                short: id[..7].to_owned(),
                id,
                summary: commit
                    .message()
                    .map_err(GitError::read)?
                    .summary()
                    .to_str_lossy()
                    .into_owned(),
                author: author.name.to_str_lossy().into_owned(),
                mine: me.is_some_and(|me| author.email == me.as_bytes()),
                time_ms: time.seconds * 1000,
            });
        }
        Ok(out)
    }

    /// Diff of `path` (relative to the workspace root): index against `HEAD` when
    /// `staged`, else work tree against index. A missing side is empty; a side
    /// holding a NUL byte makes the diff `binary` without text.
    pub fn diff(&self, path: &str, staged: bool) -> Result<GitDiff, GitError> {
        let repo = self.open()?;
        let full = format!("{}{path}", self.prefix());
        let index = repo.index_or_empty().map_err(GitError::read)?;
        let indexed = match index.entry_by_path(full.as_bytes().as_bstr()) {
            Some(e) => blob(&repo, e.id)?,
            None => Vec::new(),
        };
        let (old, new) = if staged {
            let head = repo.head().map_err(GitError::read)?;
            let old = match head.id() {
                Some(id) => {
                    let tree = repo
                        .find_commit(id)
                        .map_err(GitError::read)?
                        .tree()
                        .map_err(GitError::read)?;
                    match tree.lookup_entry_by_path(&full).map_err(GitError::read)? {
                        Some(e) => blob(&repo, e.object_id())?,
                        None => Vec::new(),
                    }
                }
                None => Vec::new(),
            };
            (old, indexed)
        } else {
            let new = match std::fs::read(self.workdir().join(&full)) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(e) => return Err(GitError::read(e)),
            };
            (indexed, new)
        };
        let binary = old.contains(&0) || new.contains(&0);
        let text = if binary {
            String::new()
        } else {
            let old = String::from_utf8_lossy(&old);
            let new = String::from_utf8_lossy(&new);
            similar::TextDiff::from_lines(old.as_ref(), new.as_ref())
                .unified_diff()
                .context_radius(3)
                .to_string()
        };
        Ok(GitDiff {
            path: path.to_owned(),
            staged,
            binary,
            text,
        })
    }

    /// Stages of `path` (relative to the workspace root) read from the index when
    /// it is conflicted; `None` when it is not.
    pub fn conflict(&self, path: &str) -> Result<Option<ConflictBlobs>, GitError> {
        let repo = self.open()?;
        let full = format!("{}{path}", self.prefix());
        let full: &BStr = full.as_bytes().as_bstr();
        let index = repo.index_or_empty().map_err(GitError::read)?;
        let stage = |stage: Stage| -> Result<Option<Vec<u8>>, GitError> {
            index
                .entry_by_path_and_stage(full, stage)
                .map(|e| blob(&repo, e.id))
                .transpose()
        };
        let blobs = ConflictBlobs {
            base: stage(Stage::Base)?,
            ours: stage(Stage::Ours)?,
            theirs: stage(Stage::Theirs)?,
        };
        if blobs.base.is_none() && blobs.ours.is_none() && blobs.theirs.is_none() {
            return Ok(None);
        }
        Ok(Some(blobs))
    }
}

/// Content of blob `id`.
fn blob(repo: &gix::Repository, id: impl Into<gix::ObjectId>) -> Result<Vec<u8>, GitError> {
    Ok(repo.find_object(id).map_err(GitError::read)?.detach().data)
}

#[cfg(test)]
mod tests;
