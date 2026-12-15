//! What changed in the work tree and where the branch stands.

use std::collections::BTreeMap;

use gix::bstr::ByteSlice;
use gix::status::index_worktree::Item as WorktreeItem;
use gix::status::plumbing::index_as_worktree::{Change, EntryStatus};
use sendrook_model::{GitFile, GitFileState, GitMerge, GitRepo};

use crate::{GitError, Repo};

impl Repo {
    /// The branch, `HEAD`, upstream distance and merge in progress, and every changed
    /// file under the workspace root (paths relative to it, sorted); `GitFile.item`
    /// is always `None`.
    pub fn status(&self) -> Result<(GitRepo, Vec<GitFile>), GitError> {
        let repo = self.open()?;
        Ok((self.repo_state(&repo)?, self.files(&repo)?))
    }

    fn repo_state(&self, repo: &gix::Repository) -> Result<GitRepo, GitError> {
        let head = repo.head().map_err(GitError::read)?;
        let head_id = head.id().map(gix::Id::detach);
        let head_name = head.referent_name().map(ToOwned::to_owned);
        let branch = head_name
            .as_ref()
            .map(|name| name.shorten().to_str_lossy().into_owned());

        let tracking = match &head_name {
            Some(name) => repo
                .branch_remote_tracking_ref_name(name.as_ref(), gix::remote::Direction::Fetch)
                .transpose()
                .map_err(GitError::read)?,
            None => None,
        };
        let upstream = tracking
            .as_ref()
            .map(|name| name.shorten().to_str_lossy().into_owned());
        let upstream_id = match &tracking {
            Some(name) => repo
                .try_find_reference(name.as_ref())
                .map_err(GitError::read)?
                .map(|mut r| r.peel_to_id().map(gix::Id::detach))
                .transpose()
                .map_err(GitError::read)?,
            None => None,
        };

        let (ahead, behind) = match (head_id, upstream_id) {
            (Some(head), Some(up)) => self.ahead_behind(head, up)?,
            _ => (0, 0),
        };

        let merging = match (merge_head(repo)?, head_id) {
            (Some(theirs), Some(head)) => Some(GitMerge {
                theirs: match (&upstream, upstream_id) {
                    (Some(name), Some(up)) if up == theirs => name.clone(),
                    _ => theirs.to_hex_with_len(7).to_string(),
                },
                remote: upstream
                    .as_deref()
                    .and_then(|name| name.split_once('/'))
                    .map(|(remote, _)| remote.to_owned()),
                commits: self.ahead_behind(theirs, head)?.0,
            }),
            _ => None,
        };

        Ok(GitRepo {
            branch,
            head: head_id.map(|id| id.to_hex_with_len(7).to_string()),
            upstream,
            ahead,
            behind,
            merging,
        })
    }

    fn files(&self, repo: &gix::Repository) -> Result<Vec<GitFile>, GitError> {
        let iter = repo
            .status(gix::progress::Discard)
            .map_err(GitError::read)?
            .untracked_files(gix::status::UntrackedFiles::Files)
            .into_iter(None)
            .map_err(GitError::read)?;
        let mut files: BTreeMap<String, GitFile> = BTreeMap::new();
        let mut conflicted = Vec::new();
        for item in iter {
            match item.map_err(GitError::read)? {
                gix::status::Item::IndexWorktree(item) => match item {
                    WorktreeItem::Modification {
                        rela_path, status, ..
                    } => {
                        let state = match status {
                            EntryStatus::Conflict { .. } => {
                                conflicted.push(rela_path.to_str_lossy().into_owned());
                                continue;
                            }
                            EntryStatus::Change(Change::Removed) => GitFileState::Deleted,
                            EntryStatus::Change(_) => GitFileState::Modified,
                            EntryStatus::IntentToAdd => GitFileState::New,
                            EntryStatus::NeedsUpdate(_) => continue,
                        };
                        self.mark(&mut files, rela_path.as_bstr(), None, state, false);
                    }
                    WorktreeItem::DirectoryContents { entry, .. } => {
                        if entry.status == gix::dir::entry::Status::Untracked {
                            self.mark(
                                &mut files,
                                entry.rela_path.as_bstr(),
                                None,
                                GitFileState::New,
                                false,
                            );
                        }
                    }
                    WorktreeItem::Rewrite { .. } => {}
                },
                gix::status::Item::TreeIndex(change) => {
                    use gix::diff::index::ChangeRef;
                    match change {
                        ChangeRef::Addition { location, .. } => {
                            self.mark(&mut files, location.as_ref(), None, GitFileState::New, true)
                        }
                        ChangeRef::Deletion { location, .. } => self.mark(
                            &mut files,
                            location.as_ref(),
                            None,
                            GitFileState::Deleted,
                            true,
                        ),
                        ChangeRef::Modification { location, .. } => self.mark(
                            &mut files,
                            location.as_ref(),
                            None,
                            GitFileState::Modified,
                            true,
                        ),
                        ChangeRef::Rewrite {
                            source_location,
                            location,
                            copy,
                            ..
                        } => {
                            let (state, from) = if copy {
                                (GitFileState::New, None)
                            } else {
                                (GitFileState::Renamed, Some(source_location.as_ref()))
                            };
                            self.mark(&mut files, location.as_ref(), from, state, true);
                        }
                    }
                }
            }
        }
        for path in conflicted {
            if let Some(rel) = self.relative(path.as_bytes().as_bstr()) {
                files.insert(
                    rel.clone(),
                    GitFile {
                        path: rel,
                        from: None,
                        state: GitFileState::Conflicted,
                        staged: false,
                        unstaged: true,
                        item: None,
                    },
                );
            }
        }
        Ok(files.into_values().collect())
    }

    /// Records a change of `path` (relative to the work tree) when it is under the
    /// workspace root. A change between `HEAD` and the index (`staged`) sets the state;
    /// a change in the work tree only adds `unstaged` to a staged entry.
    fn mark(
        &self,
        files: &mut BTreeMap<String, GitFile>,
        path: &gix::bstr::BStr,
        from: Option<&gix::bstr::BStr>,
        state: GitFileState,
        staged: bool,
    ) {
        let Some(rel) = self.relative(path) else {
            return;
        };
        let from = from.and_then(|from| self.relative(from));
        let entry = files.entry(rel.clone()).or_insert_with(|| GitFile {
            path: rel,
            from: None,
            state,
            staged: false,
            unstaged: false,
            item: None,
        });
        if staged {
            entry.staged = true;
            entry.state = state;
            entry.from = from;
        } else {
            entry.unstaged = true;
        }
    }

    /// `path` without the workspace prefix; `None` outside the workspace.
    fn relative(&self, path: &gix::bstr::BStr) -> Option<String> {
        path.strip_prefix(self.prefix().as_bytes())
            .map(|rel| rel.to_str_lossy().into_owned())
    }
}

/// The commit being merged, from `MERGE_HEAD`.
fn merge_head(repo: &gix::Repository) -> Result<Option<gix::ObjectId>, GitError> {
    let text = match std::fs::read_to_string(repo.git_dir().join("MERGE_HEAD")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(GitError::read(e)),
    };
    let hex = text.lines().next().unwrap_or_default().trim();
    gix::ObjectId::from_hex(hex.as_bytes())
        .map(Some)
        .map_err(GitError::read)
}

#[cfg(test)]
mod tests;
